use v5.36;
use utf8;
use Test::More;
use FindBin;
use lib "$FindBin::Bin/lib";
use MoofTest;
use JSON::PP ();
use Moof::Foundation qw(:all);
use Moof::InstallerJS qw(compare_versions);


# What a question asks, through the public methods.
sub ask ($op, $q) {
    my ($string, $options, $range) = @$q{qw(string matchingOptions range)};
    return { result => compare(@$q{qw(a b options range)}) } if $op eq 'string_compare';
    return { string => $q->{template} ? NSRegularExpression->escaped_template_for_string($string) : NSRegularExpression->escaped_pattern_for_string($string) } if $op eq 'regex_escape';

    my $re = NSRegularExpression->new(@$q{qw(pattern options)});
    my $count = sub { $re->number_of_matches_in_string($string, $options, $range) };
    return { groups => $re->number_of_capture_groups, names => $re->{names} } if $op eq 'regex_info';
    return { count => $count->() } if $op eq 'regex_count';
    return { matches => [map { $_->{ranges} } $q->{limit} ? grep { defined } $re->first_match_in_string($string, $options, $range) : $re->matches_in_string($string, $options, $range)] } if $op eq 'regex_matches';
    return { string => $re->string_by_replacing_matches_in_string($string, $options, $range, $q->{template}), count => $count->() } if $op eq 'regex_replace';
    return { string => $re->replacement_string_for_result(bless({ ranges => $q->{match} }, 'Moof::Foundation::NSTextCheckingResult'), $string, $q->{offset}, $q->{template}) } if $op eq 'regex_replacement';
    die $op;
}

for my $case (['regular-expressions', 633, 40], ['string-comparisons', 520, 17]) {
    my ($name, @counts) = @$case;
    my ($asked, $halves, $wrong) = (0, 0, 0);
    my $json = JSON::PP->new->utf8->canonical;
    open my $in, '<:raw', "$spec/foundation/$name.ndjson" or die $!;
    while (my $line = <$in>) {
        $asked++;
        # half of a surrogate pair
        $halves++, next if $line =~ /\\ud[89a-f]/;
        my $question = $json->decode($line);
        my $answer = eval { ask(@$question{qw(op request)}) } || (ref $@ ? $@->code : die $@);
        my $expected = $question->{error} || $question->{response};
        ($answer, $expected) = map { ref $_ ? $json->encode($_) : $_ } $answer, $expected;
        is($answer, $expected, "line $.") if $answer ne $expected && $wrong++ < 10;
    }
    is_deeply([$asked, $halves, $wrong], [@counts, 0], $name);
}

my $match = NSRegularExpression->new('(?<major>\d+)\.(\d+)(x)?')->first_match_in_string('🍎 14.8');
is_deeply([map { $match->text($_) } undef, 'major', 1, 2, 3, 4, 'minor'], ['14.8', 14, 14, 8, undef, undef, undef], 'the texts');
is_deeply($match->range, [3, 4], 'the range');
is_deeply($match->range_with_name('major'), [3, 2], 'the range of a name');
is($match->range_at_index(3)->[0], NSNotFound, 'a group that took no part');
like(dies { $match->range_at_index(4) }, qr/no range 4/, 'a group that is not there');
is(NSRegularExpression->new('.')->first_match_in_string('🍎', 0, [1, 1])->text, undef, 'half of a character');

is_deeply(dies { NSRegularExpression->new('(') }->values, { error => 'U_REGEX_MISMATCHED_PAREN' }, 'not a pattern');
is(dies { compare('a', 'b', 0, [1, 5]) }->code, 'range-outside-string', 'a range');
is(dies { compare('a', 'b', -1) }->code, 'options-unknown', 'options');
is(dies { NSRegularExpression->new('(?s).')->string_by_replacing_matches_in_string('🍎', 0, [1, 1], '') }->code, 'string-half-pair', 'half of a character that is left');
is(NSRegularExpression->new('x')->string_by_replacing_matches_in_string('\ud83x', 0, undef, 'd'), '\ud83d', 'what looks like one');

open my $in, '<:raw', "$spec/installerjs/versions.json" or die $!;
my $cases = JSON::PP::decode_json(do { local $/; <$in> });
($cases) = grep { ref $_ eq 'ARRAY' } values %$cases if ref $cases eq 'HASH';
my @wrong = grep { compare_versions(@$_[0, 1]) != $_->[2] } @$cases;
is_deeply(\@wrong, [], 'versions');
cmp_ok(scalar @$cases, '>', 500, 'all of them');

done_testing;
