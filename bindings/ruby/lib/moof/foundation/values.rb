# frozen_string_literal: true

require "date"
require "json"
require "set"
require "time"

module Moof
  module Foundation
    # Bytes, as opposed to text: NSData.new(File.binread(path)).
    class NSData
      attr_reader :bytes

      def initialize(bytes)
        raise TypeError, "moof: bytes must be a String, not #{bytes.class}" unless bytes.is_a?(String)

        @bytes = bytes.b.freeze
        freeze
      end

      def ==(other)
        other.is_a?(NSData) && bytes == other.bytes
      end
      alias eql? ==

      def hash
        [NSData, bytes].hash
      end
    end

    # A key path as the argument of a %K. A String does the same there.
    KeyPath = Struct.new(:key_path)

    # Values in the encoding of spec/foundation/wire.md.
    module Wire # :nodoc:
      # what the library reads, and what stops a list that contains itself
      DEEPEST = 128
      INTEGERS = (-(1 << 63)...(1 << 63)).freeze

      module_function

      def json(value)
        JSON.generate([encode(value)], max_nesting: false)[1..-2]
      end

      def encode(value, depth = 0)
        raise ArgumentError, "moof: a value nests too deep, or contains itself" if depth > DEEPEST

        case value
        when nil, true, false then value
        when String then Native.utf8(value)
        when Symbol then Native.utf8(value.to_s)
        when Integer
          raise RangeError, "moof: #{value} doesn't fit in 64 bits" unless INTEGERS.cover?(value)

          value
        when Float then { "real" => real(value) }
        when Array then value.map { |item| encode(item, depth + 1) }
        when Hash then { "dictionary" => named(value, "a key of a Hash", depth + 1) }
        when Set then { "set" => value.map { |item| encode(item, depth + 1) } }
        when Time, DateTime then { "date" => date(value) }
        when NSData then { "data" => [value.bytes].pack("m0") }
        else raise TypeError, "moof: a predicate can't use a #{value.class}"
        end
      end

      # A Hash of values, whose keys can be Strings or Symbols.
      def named(values, what, depth = 0)
        values.each_with_object({}) do |(key, value), named|
          raise TypeError, "moof: #{what} must be a String or a Symbol, not #{key.class}" unless key.is_a?(String) || key.is_a?(Symbol)

          key = Native.utf8(key.to_s)
          raise ArgumentError, "moof: #{key.inspect} is there as a String and as a Symbol" if named.key?(key)

          named[key] = encode(value, depth)
        end
      end

      def real(value)
        return value.positive? ? "+Inf" : "-Inf" if value.infinite?

        value.to_s
      end

      def date(value)
        value.to_time.getutc.iso8601(9).sub(/\.?0+Z\z/, "Z")
      end

      # The object for a request, with the names of its variables checked.
      def variables(values)
        raise TypeError, "moof: variables must be a Hash, not #{values.class}" unless values.is_a?(Hash)

        JSON.generate(named(values, "the name of a variable"), max_nesting: false)
      end

      def arguments(values)
        JSON.generate(values.map { |value| value.is_a?(KeyPath) ? { "keypath" => Native.utf8(value.key_path) } : { "value" => encode(value) } }, max_nesting: false)
      end
    end
    private_constant :Wire
  end
end
