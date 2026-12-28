# frozen_string_literal: true

require "fiddle"
require "json"

module Moof
  # The Rust library, called through the C functions of moof.h.
  module Native # :nodoc:
    NAME = case RUBY_PLATFORM
           when /darwin/ then "libmoof_c.dylib"
           when /mswin|mingw/ then "moof_c.dll"
           else "libmoof_c.so"
           end
    # for the library to stay loaded
    LIBRARY = Fiddle.dlopen(File.expand_path("native/#{NAME}", __dir__))

    pointer, size = Fiddle::TYPE_VOIDP, Fiddle::TYPE_SIZE_T
    function = ->(name, arguments, result) { Fiddle::Function.new(LIBRARY[name], arguments, result) }
    CALL = function.("moof_call_json", [pointer, size, pointer, size, pointer], pointer)
    PARSE = function.("moof_parse_json", [pointer, size, pointer], pointer)
    EVALUATE = function.("moof_evaluate_json", [pointer, size, pointer], pointer)
    RELEASES = function.("moof_releases_json", [pointer], pointer)
    FREE = function.("moof_free", [pointer, size], Fiddle::TYPE_VOID)
    private_constant :LIBRARY, :CALL, :PARSE, :EVALUATE, :RELEASES, :FREE

    module_function

    def call_json(op, request)
      answer(CALL, op, op.bytesize, request, request.bytesize)
    end

    def parse_json(request)
      answer(PARSE, request, request.bytesize)
    end

    def evaluate_json(request)
      answer(EVALUATE, request, request.bytesize)
    end

    def releases_json
      answer(RELEASES)
    end

    # The response of a call as a Hash. A bug in the library is a RuntimeError.
    def call(op, request)
      text = call_json(op, request)
      response = JSON.parse(text, max_nesting: false)
      raise "moof: #{response["error"]["message"]}" if response["error"] && response["error"]["code"] == "internal-error"

      response
    end

    # The JSON of a string of the caller's.
    def string(name, value)
      raise TypeError, "moof: #{name} must be a String, not #{value.class}" unless value.is_a?(String)

      JSON.generate([utf8(value)])[1..-2]
    end

    # The string in UTF-8. Bytes without an encoding are only text if they are ASCII.
    def utf8(value)
      text = value.encoding == Encoding::UTF_8 ? value : value.encode(Encoding::UTF_8)
      raise ArgumentError, "moof: a string isn't valid UTF-8" unless text.valid_encoding?

      text
    rescue EncodingError
      raise ArgumentError, "moof: a string isn't valid #{value.encoding} text (wrap data in Moof::Foundation::NSData)"
    end

    def answer(function, *arguments)
      length = "\0".b * Fiddle::SIZEOF_SIZE_T
      buffer = function.call(*arguments, length)
      raise "moof: a bug in the library stopped the call" if buffer.null?

      length = length.unpack1("J")
      begin
        buffer[0, length].force_encoding(Encoding::UTF_8)
      ensure
        FREE.call(buffer, length)
      end
    end
    private_class_method :answer
  end
  private_constant :Native
end
