# frozen_string_literal: true

require_relative "helper"

# Every line of the fixtures: the request goes in as it is, and the response has to be exactly the same.
class FixturesTest < Minitest::Test
  # it is private
  NATIVE = Moof.module_eval { const_get(:Native) }

  def answer(call, request)
    case call
    when "releases" then NATIVE.releases_json
    when "parse" then NATIVE.parse_json(request)
    when "evaluate" then NATIVE.evaluate_json(request)
    when "call"
      # this names the op, and holds its request as text
      named = JSON.parse(request)
      NATIVE.call_json(named["op"], named["request"])
    else flunk "no function for #{call}"
    end
  end

  def test_fixtures
    count = 0
    Dir[File.join(SPEC, "nspredicate/fixtures/*.ndjson")].each do |file|
      File.foreach(file, encoding: "UTF-8") do |line|
        fixture = JSON.parse(line)
        response = answer(fixture["call"], fixture["request"])
        assert_equal fixture["response"], response, fixture["id"] unless response == fixture["response"]
        count += 1
      end
    end
    assert_operator count, :>, 23_000
  end
end
