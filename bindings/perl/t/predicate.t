use v5.36;
use utf8;
use Test::More;
use FindBin;
use lib "$FindBin::Bin/lib";
use MoofTest;
use JSON::PP ();
use Time::Piece ();
use Moof::Foundation qw(:all);

sub predicate { my ($format, @arguments) = @_; return NSPredicate->predicate_with_format($format, \@arguments) }
sub holds { return predicate(@_)->evaluate_with_object }

my $mac = { machine_type => 'laptop', os_vers => '14.8.7' };
my $p = predicate('machine_type == "laptop" AND os_vers BEGINSWITH "14."');
ok($p->evaluate_with_object($mac), 'true');
ok(!$p->evaluate_with_object({ machine_type => 'desktop', os_vers => '14.8.7' }), 'false');

subtest values => sub {
    ok(holds('%@ == nil', undef), 'undef');
    ok(holds('%@ == YES', JSON::PP::true()), 'JSON::PP::true');
    ok(holds('%@ == NO', \0), '\0');
    ok(holds('%@ == YES', 1 == 1), 'true');
    ok(holds('%@ == 9223372036854775807', 9_223_372_036_854_775_807), 'a large number');
    ok(holds('%@ / 2 == 3', 7), 'a whole number');
    ok(holds('%@ / 2 == 3.5', 7.5 - 0.5), 'a real');
    ok(holds("%\@ == '7'", '7'), 'a string');
    ok(holds('%@ == 1e300 * 1e300', 9**9**9), 'infinity');
    ok(holds('%@ == 1e25', 1e25), 'a large real');
    ok(holds('%@ == 0.1', 0.1), 'a real with all of its digits');
    ok(holds('%@[1] == 2', [1, 2]), 'a list');
    ok(holds('%@.@count == 2', NSSet(1, 2, 1)), 'a set');
    ok(holds("%\@.a.b == 'é🍎'", { a => { b => 'é🍎' } }), 'dictionaries');
    ok(holds('%@ == %@', NSData("\xff\x00"), NSData("\xff\x00")), 'data');
    ok(holds('%@ == CAST(3600, "NSDate")', Time::Piece->strptime(978_307_200 + 3600, '%s')), 'Time::Piece');
    ok(holds('%@ == CAST(0.25, "NSDate")', bless {}, 'Quarter'), 'something else with an epoch');
};
sub Quarter::epoch { return 978_307_200 }
sub Quarter::nanosecond { return 250_000_000 }

subtest 'values that are not there' => sub {
    my $list = [];
    push @$list, $list;
    for my $case (
        ["can't use a CODE", sub { 1 }], ["can't use a Nobody", bless {}, 'Nobody'], ['a surrogate', do { no warnings; chr 0xD800 }],
        ["doesn't fit in 64 bits", 9_223_372_036_854_775_808], ['contains itself', $list],
    ) {
        my ($message, $value) = @$case;
        like(dies { holds('%@ == 1', $value) }, qr/$message.* at \Q$0\E/, $message);
    }
    like(dies { NSPredicate->predicate_with_format('a == 1', [], releas => '10.9') }, qr/no option releas/, 'an option');
    @$list = ();
};

subtest 'key paths and variables' => sub {
    ok(predicate("%K == 'laptop'", 'machine_type')->evaluate_with_object($mac), 'a string');
    ok(predicate("%K == 'laptop'", KeyPath('machine_type'))->evaluate_with_object($mac), 'KeyPath');
    my $p = predicate('a == $b');
    ok($p->evaluate_with_object({ a => 1 }, { b => 1 }), 'a variable');
    my $filled = $p->predicate_with_substitution_variables({ b => 1 });
    is("$filled", 'a == 1', 'filled in');
    ok(predicate("now() == CAST(1, 'NSDate')")->evaluate_with_object(undef, undef, now => Time::Piece->strptime(978_307_201, '%s')), 'now');
    my $r = predicate('random() < 0.5');
    my @seeds = (0 .. 19, '18446744073709551615');
    is_deeply([map { $r->evaluate_with_object(undef, {}, random => $_) } @seeds], [map { $r->evaluate_with_object(undef, {}, random => $_) } @seeds], 'random');
    like(dies { $r->evaluate_with_object(undef, {}, random => -1) }, qr/random must be/, 'a seed that is not one');
};

subtest errors => sub {
    my $error = dies { predicate("'é' ==") };
    isa_ok($error, 'Moof::Foundation::PredicateParseError');
    isa_ok($error, 'Moof::Foundation::FoundationError');
    is_deeply([$error->code, $error->phase, $error->position], ['expected-value', 'parse', 6], 'what it has');
    like("$error", qr/ at \Q$0\E line \d+\.\n\z/, 'where it happened');
    $error = dies { predicate('a == $b')->evaluate_with_object({ a => 1 }) };
    isa_ok($error, 'Moof::Foundation::PredicateEvaluationError');
    is($error->code, 'variable-not-bound', 'its code');
    my $result = predicate("a < 'x'")->evaluate_detailed({ a => 1 });
    is($result->{result}, undef, 'no result');
    isa_ok($result->{error}, 'Moof::Foundation::PredicateEvaluationError');
    $result = predicate('a == 1')->evaluate_detailed({ a => 1 });
    ok($result->{result} && !$result->{error} && !@{ $result->{warnings} }, 'a result');
};

subtest releases => sub {
    my @releases = releases();
    is($releases[0]{macos}, '10.4.11', 'the oldest');
    my ($default) = grep { $_->{default} } @releases;
    my $p = NSPredicate->predicate_with_format('a == 1', [], release => '10.9');
    like($p->release, qr/\A10\.9/, 'one that was asked for');
    is($p->with_release->release, $default->{name}, 'the default');
    is(dies { NSPredicate->predicate_with_format('name ==[c] "ana"', [], release => '10.5.8') }->code, 'release-doesnt-parse', 'one that does not parse it');
    is_deeply([map { $_->{code} } NSPredicate->predicate_with_format('a == 1', [], release => '13.1')->warnings], ['release-not-recorded'], 'a warning');
};

subtest 'text, equality and storing' => sub {
    my $p = predicate('a == 1 && b in {1,2}');
    is($p->predicate_format, 'a == 1 AND b IN {1, 2}', 'the text');
    ok($p == predicate('a == 1 && b in {1,2}'), 'the same');
    ok($p != predicate('a == 1 AND b in {1,2}'), 'another format');
    ok($p->is_equal(predicate('a == 1.0 AND b in {1,2}')), 'isEqual:');
    ok(!$p->is_equal(predicate('a == 2')), 'not isEqual:');
    ok($p == NSPredicate->from_json($p->to_json), 'stored');
    is(dies { NSPredicate->from_json('{}') }->code, 'compiled-invalid', 'not one');
    is(NSPredicate->predicate_with_value(1)->predicate_format, 'TRUEPREDICATE', 'a value');
    $p = predicate('a == 1');
    predicate("a == $_") for 2 .. 1100;
    ok($p->evaluate_with_object({ a => 1 }), 'one that the library has forgotten');
};

done_testing;
