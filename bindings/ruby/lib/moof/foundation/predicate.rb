# frozen_string_literal: true

require_relative "errors"
require_relative "values"

module Moof
  module Foundation
    # What evaluate_detailed gives. The result is nil if there is an error.
    PredicateResult = Struct.new(:result, :error, :warnings, :release)

    # A predicate and the macOS release that it behaves as. It never changes, and threads can share it.
    #
    #   p = NSPredicate.predicate_with_format("os_vers BEGINSWITH %@", "14.")
    #   p.evaluate_with_object({ "os_vers" => "14.8.7" })  # => true
    #   macs.select(&p)
    class NSPredicate
      # The library never remembers a longer one, so it is sent as it is.
      REMEMBERED_BYTES = 1 << 20
      private_constant :REMEMBERED_BYTES

      class << self
        private :new

        # predicateWithFormat:argumentArray:. The release is one by its name, build or version, such as "10.9", and the default is the newest. Raises PredicateParseError.
        def predicate_with_format(format, *arguments, release: nil)
          made("compile", %("format":#{Native.string("format", format)},"arguments":#{Wire.arguments(arguments)}#{release_member(release)}))
        end

        # predicateWithValue:, which answers the value for every object.
        def predicate_with_value(value, release: nil)
          raise TypeError, "moof: value must be true or false, not #{value.class}" unless [true, false].include?(value)

          predicate_with_format(value ? "TRUEPREDICATE" : "FALSEPREDICATE", release: release)
        end

        # Reads what to_json gave, here or in another language. This is safe with text that you don't trust.
        def from_json(text)
          # as a string, so that a text that isn't JSON is a wrong encoding rather than a wrong request
          made("decode", %("compiled":#{Native.string("text", text)}))
        end

        def made(op, members) # :nodoc:
          response = Native.call(op, "{#{members}}")
          raise error(response) if response["error"]

          new(response)
        end

        def error(response) # :nodoc:
          kind = response["error"]["phase"] == "evaluate" ? PredicateEvaluationError : PredicateParseError
          kind.new(response["error"], warnings(response))
        end

        def warnings(response) # :nodoc:
          (response["warnings"] || []).map { |warning| PredicateWarning.new(warning["code"], warning["message"]).freeze }.freeze
        end

        def release_member(release) # :nodoc:
          release.nil? ? "" : %(,"release":#{Native.string("release", release)})
        end
      end
      private_class_method :made, :release_member

      # The full name of the macOS release that this behaves as. If you asked for another one, there is a warning about it.
      attr_reader :release
      # The warnings from making this predicate, as PredicateWarnings.
      attr_reader :warnings

      def initialize(response)
        @encoding = response["compiled"].freeze
        @id = %({"id":"#{response["derived"]["id"]}"}) if @encoding.bytesize <= REMEMBERED_BYTES
        @key = response["derived"]["key"].freeze
        @release = response["release"].freeze
        @warnings = NSPredicate.warnings(response)
        freeze
      end

      # evaluateWithObject:substitutionVariables:. An object is a Hash with Strings or Symbols as keys, or any other value.
      #
      # now is the Time that now() returns, which is the current one by default. random is the seed for random() and randomn:, from 0 to 2**64 - 1, with which they give the same numbers each time. These aren't keywords because Ruby before 3.0 would look for them in the object.
      #
      # Raises PredicateEvaluationError where NSPredicate would raise an exception.
      def evaluate_with_object(object = nil, variables = {}, now = nil, random = nil)
        response = evaluate(object, variables, now, random)
        raise NSPredicate.error(response) if response["error"]

        response["result"]
      end
      alias === evaluate_with_object

      # The same with the warnings of the evaluation, and with an error returned rather than raised.
      def evaluate_detailed(object = nil, variables = {}, now = nil, random = nil)
        response = evaluate(object, variables, now, random)
        error = NSPredicate.error(response) if response["error"]
        PredicateResult.new(response["result"], error, NSPredicate.warnings(response), response["release"])
      end

      # For macs.select(&predicate).
      def to_proc
        ->(object) { evaluate_with_object(object) }
      end

      # predicateWithSubstitutionVariables:.
      def predicate_with_substitution_variables(variables)
        changed("with_substitution_variables", %(,"variables":#{Wire.variables(variables)}))
      end

      # The predicate as another macOS release reads it, or the newest for nil.
      def with_release(release)
        changed("with_release", NSPredicate.send(:release_member, release))
      end

      # predicateFormat, the text that NSPredicate has for this on its release. It can't always be parsed again.
      def predicate_format
        response = call("predicate_format", "")
        raise NSPredicate.error(response) if response["error"]

        response["format"]
      end
      alias to_s predicate_format

      def inspect
        "#<#{self.class} #{self} (#{release})>"
      end

      # isEqual:, by which 1 and 1.0 are the same.
      def is_equal(other)
        raise TypeError, "moof: other must be an NSPredicate, not #{other.class}" unless other.is_a?(NSPredicate)

        response = Native.call("is_equal", %({"a":#{to_json},"b":#{other.to_json}}))
        raise NSPredicate.error(response) if response["error"]

        response["result"]
      end

      # Whether the other has the same format, arguments and release.
      def ==(other)
        other.is_a?(NSPredicate) && key == other.key
      end
      alias eql? ==

      def hash
        key.hash
      end

      # The predicate as JSON text, to store or to give to another language. The arguments are the ones that JSON.generate passes, and aren't used.
      def to_json(*)
        @encoding
      end

      protected

      attr_reader :key

      private

      def changed(op, members)
        NSPredicate.send(:made, op, %("compiled":#{@encoding}#{members}))
      end

      def evaluate(object, variables, now, random)
        members = %(,"object":#{Wire.json(object)})
        members += %(,"variables":#{Wire.variables(variables)}) unless variables.nil? || variables == {}
        members += %(,"now":"#{moment(now)}") unless now.nil?
        members += %(,"random":"#{seed(random)}") unless random.nil?
        call("evaluate", members, ',"remember":true')
      end

      def moment(now)
        raise TypeError, "moof: now must be a Time, not #{now.class}" unless now.is_a?(Time) || now.is_a?(DateTime)

        Wire.date(now)
      end

      def seed(random)
        raise TypeError, "moof: random must be an Integer, not #{random.class}" unless random.is_a?(Integer)
        raise RangeError, "moof: random must be from 0 to 2**64 - 1" unless (0...(1 << 64)).cover?(random)

        random
      end

      # Calls with the id that the library remembers the predicate by, and with all of it where it doesn't anymore.
      def call(op, members, remember = "")
        if @id
          response = Native.call(op, %({"compiled":#{@id}#{members}}))
          return response unless response["error"] && response["error"]["code"] == "compiled-not-cached"
        end
        Native.call(op, %({"compiled":#{@encoding}#{members}#{remember if @id}}))
      end
    end
  end
end
