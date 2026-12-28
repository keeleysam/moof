# frozen_string_literal: true

require_relative "helper"

class PredicateTest < Minitest::Test
  include Moof::Foundation

  MAC = { "machine_type" => "laptop", "os_vers" => "14.8.7" }.freeze

  def predicate(format, *arguments)
    NSPredicate.predicate_with_format(format, *arguments)
  end

  def holds(format, *arguments)
    predicate(format, *arguments).evaluate_with_object
  end

  def test_evaluates
    p = predicate('machine_type == "laptop" AND os_vers BEGINSWITH "14."')
    assert_equal true, p.evaluate_with_object(MAC)
    assert_equal false, p.evaluate_with_object({ "machine_type" => "desktop", "os_vers" => "14.8.7" })
    assert_equal true, p.evaluate_with_object({ machine_type: "laptop", os_vers: "14.8.7" })
    assert_equal true, p.evaluate_with_object({ machine_type: "laptop", "os_vers" => "14.8.7" })
    assert_equal [MAC], [MAC, { "machine_type" => "x", "os_vers" => "" }].select(&p)
    assert_equal(:yes, case MAC when p then :yes end)
  end

  def test_an_object_can_have_keys_with_the_names_of_arguments
    assert_equal true, predicate("now == 1 AND random == 2 AND variables == 3").evaluate_with_object({ now: 1, random: 2, variables: 3 })
  end

  def test_values
    assert holds("%@ == nil", nil)
    assert holds("%@ == YES", true)
    assert holds("%@ == 'a'", :a)
    assert holds("%@ == 9223372036854775807", (1 << 63) - 1)
    assert holds("%@ / 2 == 3", 7)
    assert holds("%@ / 2 == 3.5", 7.0)
    assert holds("%@ == 1e300 * 1e300", Float::INFINITY)
    assert holds("-%@ == 1e300 * 1e300", -Float::INFINITY)
    assert holds("%@ == 1e25", 1e25)
    assert holds("%@ == 0.0000001", 1e-7)
    assert holds("%@[1] == 2", [1, 2])
    assert holds("%@.@count == 2", Set.new([1, 2, 1.0]))
    assert holds("%@.a.b == 'é🍎'", { "a" => { "b" => "é🍎" } })
    assert holds("%@ == %@", NSData.new("\xff\x00".b), NSData.new("\xff\x00".b))
    assert holds("%@ == CAST(0.25, 'NSDate')", Time.utc(2001, 1, 1, 0, 0, Rational(1, 4)))
    assert holds("%@ == CAST(3600, 'NSDate')", Time.new(2001, 1, 1, 3, 0, 0, "+02:00"))
    assert holds("%@ == CAST(0, 'NSDate')", DateTime.new(2001, 1, 1))
    assert holds("%@ == 'é'", "é".encode("ISO-8859-1"))
    assert holds("%@ == 'a'", "a".b)
  end

  def test_values_that_are_not_there
    assert_raises(TypeError) { holds("%@ == 1", Object.new) }
    assert_raises(TypeError) { holds("%@ == 1", Date.today) }
    assert_raises(TypeError) { holds("%@ == 1", { 1 => 2 }) }
    assert_raises(RangeError) { holds("%@ == 1", 1 << 63) }
    assert_raises(ArgumentError) { holds("%@ == 1", "\xff") }
    assert_raises(ArgumentError) { holds("%@ == 1", "\xff".b) }
    assert_raises(ArgumentError) { holds("%@ == 1", { "a" => 1, a: 2 }) }
    list = []
    list << list
    assert_raises(ArgumentError) { holds("%@ == 1", list) }
  end

  def test_key_paths
    assert predicate("%K == 'laptop'", "machine_type").evaluate_with_object(MAC)
    assert predicate("%K == 'laptop'", KeyPath.new("machine_type")).evaluate_with_object(MAC)
  end

  def test_variables_now_and_random
    p = predicate("a == $b")
    assert p.evaluate_with_object({ "a" => 1 }, { "b" => 1 })
    assert p.evaluate_with_object({ "a" => 1 }, { b: 1 })
    filled = p.predicate_with_substitution_variables({ "b" => 1 })
    assert filled.evaluate_with_object({ "a" => 1 })
    assert_equal "a == 1", filled.to_s
    assert_equal "variable-not-bound", assert_raises(PredicateEvaluationError) { p.evaluate_with_object({ "a" => 1 }) }.code
    assert predicate("now() == CAST(1, 'NSDate')").evaluate_with_object(nil, {}, Time.utc(2001, 1, 1, 0, 0, 1))
    r = predicate("random() < 0.5")
    assert_equal Array.new(20) { |i| r.evaluate_with_object(nil, {}, nil, i) }, Array.new(20) { |i| r.evaluate_with_object(nil, {}, nil, i) }
    assert_raises(RangeError) { r.evaluate_with_object(nil, {}, nil, -1) }
  end

  def test_errors
    error = assert_raises(PredicateParseError) { predicate("'é' ==") }
    assert_equal ["expected-value", "parse", 6], [error.code, error.phase, error.position]
    assert_kind_of FoundationError, error
    result = predicate("a < 'x'").evaluate_detailed({ "a" => 1 })
    assert_nil result.result
    assert_kind_of PredicateEvaluationError, result.error
    result = predicate("a == 1").evaluate_detailed({ "a" => 1 })
    assert_equal [true, nil, []], [result.result, result.error, result.warnings]
  end

  def test_releases
    assert_equal "10.4.11", releases_of.first.macos
    assert_equal 1, releases_of.count(&:default)
    p = NSPredicate.predicate_with_format("a == 1", release: "10.9")
    assert_match(/\A10\.9/, p.release)
    assert_equal releases_of.find(&:default).name, p.with_release(nil).release
    assert_equal "release-doesnt-parse", assert_raises(PredicateParseError) { NSPredicate.predicate_with_format('name ==[c] "ana"', release: "10.5.8") }.code
    assert_equal ["release-not-recorded"], NSPredicate.predicate_with_format("a == 1", release: "13.1").warnings.map(&:code)
  end

  def releases_of
    Moof::Foundation.releases
  end

  def test_text_equality_and_storing
    p = predicate("a == 1 && b in {1,2}")
    assert_equal "a == 1 AND b IN {1, 2}", p.predicate_format
    assert_includes p.inspect, p.to_s
    assert_equal p, predicate("a == 1 && b in {1,2}")
    assert_equal 1, [p, predicate("a == 1 && b in {1,2}")].uniq.length
    refute_equal p, predicate("a == 1 AND b in {1,2}")
    assert p.is_equal(predicate("a == 1.0 AND b in {1,2}"))
    refute p.is_equal(predicate("a == 2"))
    stored = NSPredicate.from_json(p.to_json)
    assert_equal p, stored
    assert_equal p, NSPredicate.from_json(JSON.generate(p))
    assert_equal "compiled-invalid", assert_raises(PredicateParseError) { NSPredicate.from_json("{}") }.code
    assert_equal "TRUEPREDICATE", NSPredicate.predicate_with_value(true).to_s
  end

  def test_a_forgotten_predicate_is_sent_again
    p = predicate("a == 1")
    1100.times { |i| predicate("a == #{i + 2}") }
    assert p.evaluate_with_object({ "a" => 1 })
    assert_equal "a == 1", p.to_s
  end

  def test_threads
    p = predicate("a == 1")
    results = Array.new(8) { |i| Thread.new { Array.new(200) { p.evaluate_with_object({ "a" => i % 2 }) }.uniq } }.map(&:value)
    assert_equal [[false], [true]] * 4, results
  end
end
