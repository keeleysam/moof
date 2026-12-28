# Every line of the fixtures: the request goes in as it is, and the response has to be exactly the same.
use v5.36;
use Test::More;
use FindBin;
use lib "$FindBin::Bin/lib";
use MoofTest;
use JSON::PP ();
use Moof;

my %answer = (
    releases => sub { Moof::Native::releases_json() },
    parse => \&Moof::Native::parse_json,
    evaluate => \&Moof::Native::evaluate_json,
    # this names the op, and holds its request as text
    call => sub { my $named = JSON::PP::decode_json($_[0]); utf8::encode($_) for @$named{qw(op request)}; Moof::Native::call_json(@$named{qw(op request)}) },
);

my ($count, $wrong) = (0, 0);
for my $file (glob "$spec/foundation/nspredicate/fixtures/*.ndjson") {
    lines_of($file, sub {
        my ($line) = @_;
        exists $line->{response} or die "a line without a response";
        my $answer = $answer{ $line->{call} }->($line->{request});
        $count++;
        is($answer, $line->{response}, $line->{id}) if $answer ne $line->{response} && $wrong++ < 10;
    });
}
is($wrong, 0, 'the responses are the same');
cmp_ok($count, '>', 23_000, "$count of them");
done_testing;
