# frozen_string_literal: true

require_relative "helper"

class StringsTest < Minitest::Test
  include Moof::Foundation

  # What a question asks, through the public methods. nil for a string that a Ruby one can't be.
  def ask(op, q)
    string, options, range = q["string"], q["matchingOptions"] || 0, q["range"]
    return { "result" => Moof::Foundation.compare(q["a"], q["b"], q["options"] || 0, range) } if op == "string_compare"
    return { "string" => NSRegularExpression.public_send(q["template"] ? :escaped_template_for_string : :escaped_pattern_for_string, string) } if op == "regex_escape"

    expression = NSRegularExpression.new(q["pattern"], q["options"] || 0)
    case op
    when "regex_info" then { "groups" => expression.number_of_capture_groups, "names" => expression.instance_variable_get(:@names) }
    when "regex_count" then { "count" => expression.number_of_matches_in_string(string, options, range) }
    when "regex_matches"
      { "matches" => (q["limit"] ? [expression.first_match_in_string(string, options, range)].compact : expression.matches_in_string(string, options, range)).map(&:ranges) }
    when "regex_replace"
      { "string" => expression.string_by_replacing_matches_in_string(string, options, range, template: q["template"]), "count" => expression.number_of_matches_in_string(string, options, range) }
    when "regex_replacement"
      result = NSTextCheckingResult.all([q["match"]], {}, string).first
      { "string" => expression.replacement_string_for_result(result, string, q["offset"] || 0, q["template"]) }
    else flunk op
    end
  end

  def test_every_recorded_question
    { "regular-expressions" => [633, 40], "string-comparisons" => [520, 17] }.each do |name, counts|
      asked = halves = 0
      File.foreach(File.join(SPEC, "#{name}.ndjson"), encoding: "UTF-8") do |line|
        asked += 1
        # half of a surrogate pair
        if line.match?(/\\ud[89a-f]/)
          halves += 1
          next
        end
        question = JSON.parse(line)
        got = begin
          ask(question["op"], question["request"])
        rescue FoundationError => e
          e.code
        end
        assert_equal question["error"] || question["response"], got, line
      end
      assert_equal counts, [asked, halves]
    end
  end

  def test_results
    match = NSRegularExpression.new('(?<major>\d+)\.(\d+)(x)?').first_match_in_string("🍎 14.8")
    assert_equal %w[14.8 14 14 8], [match.text, match["major"], match[1], match[2]]
    assert_equal NSRange.new(3, 4), match.range
    assert_equal NSRange.new(3, 2), match.range_with_name("major")
    assert_equal NSNotFound, match.range_at_index(3).location
    assert_nil match[3]
    assert_nil match[4]
    assert_nil match["minor"]
    assert_raises(IndexError) { match.range_at_index(4) }
    # a range that starts in the middle of the apple
    assert_nil NSRegularExpression.new(".").first_match_in_string("🍎", 0, NSRange.new(1, 1)).text
  end

  def test_errors
    assert_equal({ "error" => "U_REGEX_MISMATCHED_PAREN" }, assert_raises(FoundationError) { NSRegularExpression.new("(") }.values)
    assert_equal "range-outside-string", assert_raises(FoundationError) { Moof::Foundation.compare("a", "b", 0, [1, 5]) }.code
    assert_equal "options-unknown", assert_raises(FoundationError) { Moof::Foundation.compare("a", "b", -1) }.code
    assert_equal "string-half-pair", assert_raises(FoundationError) { NSRegularExpression.new("b").string_by_replacing_matches_in_string("🍎", 0, [1, 1], template: "") && NSRegularExpression.new("(?s).").string_by_replacing_matches_in_string("🍎", 0, [1, 1], template: "") }.code
    assert_equal '\ud83d', NSRegularExpression.new("x").string_by_replacing_matches_in_string('\ud83x', template: "d")
    assert_raises(TypeError) { Moof::Foundation.compare("a", 1) }
  end

  def test_installerjs
    cases = JSON.parse(File.read(File.join(SPEC, "../installerjs/versions.json"), encoding: "UTF-8"))
    cases = cases.values.find { |v| v.is_a?(Array) } if cases.is_a?(Hash)
    cases.each { |a, b, result| assert_equal result, Moof::InstallerJS.compare_versions(a, b), [a, b].inspect }
    assert_operator cases.length, :>, 500
  end
end
