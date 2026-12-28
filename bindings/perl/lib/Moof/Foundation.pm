package Moof::Foundation;

use v5.36;
no warnings qw(experimental::builtin recursion);

use B ();
use Carp ();
use Exporter 'import';
use MIME::Base64 ();
use POSIX ();
use Scalar::Util ();
use Moof;

use constant {
    NSNotFound => 9_223_372_036_854_775_807,

    NSOrderedAscending => -1,
    NSOrderedSame => 0,
    NSOrderedDescending => 1,

    # NSBackwardsSearch, NSAnchoredSearch and NSRegularExpressionSearch have no effect in compare, as on a Mac.
    NSCaseInsensitiveSearch => 1,
    NSLiteralSearch => 2,
    NSBackwardsSearch => 4,
    NSAnchoredSearch => 8,
    NSNumericSearch => 64,
    NSDiacriticInsensitiveSearch => 128,
    NSWidthInsensitiveSearch => 256,
    NSForcedOrderingSearch => 512,
    NSRegularExpressionSearch => 1024,

    NSRegularExpressionCaseInsensitive => 1,
    NSRegularExpressionAllowCommentsAndWhitespace => 2,
    NSRegularExpressionIgnoreMetacharacters => 4,
    NSRegularExpressionDotMatchesLineSeparators => 8,
    NSRegularExpressionAnchorsMatchLines => 16,
    NSRegularExpressionUseUnixLineSeparators => 32,
    NSRegularExpressionUseUnicodeWordBoundaries => 64,

    NSMatchingAnchored => 4,
    NSMatchingWithTransparentBounds => 8,
    NSMatchingWithoutAnchoringBounds => 16,

    # so that NSPredicate->predicate_with_format works without the whole name
    NSPredicate => 'Moof::Foundation::NSPredicate',
    NSRegularExpression => 'Moof::Foundation::NSRegularExpression',
};

our @EXPORT_OK = qw(
    compare releases KeyPath NSData NSSet
    NSNotFound
    NSOrderedAscending
    NSOrderedSame
    NSOrderedDescending
    NSCaseInsensitiveSearch
    NSLiteralSearch
    NSBackwardsSearch
    NSAnchoredSearch
    NSNumericSearch
    NSDiacriticInsensitiveSearch
    NSWidthInsensitiveSearch
    NSForcedOrderingSearch
    NSRegularExpressionSearch
    NSRegularExpressionCaseInsensitive
    NSRegularExpressionAllowCommentsAndWhitespace
    NSRegularExpressionIgnoreMetacharacters
    NSRegularExpressionDotMatchesLineSeparators
    NSRegularExpressionAnchorsMatchLines
    NSRegularExpressionUseUnixLineSeparators
    NSRegularExpressionUseUnicodeWordBoundaries
    NSMatchingAnchored
    NSMatchingWithTransparentBounds
    NSMatchingWithoutAnchoringBounds
    NSPredicate
    NSRegularExpression
);
our %EXPORT_TAGS = (all => \@EXPORT_OK);

require Moof::Foundation::Errors;
require Moof::Foundation::NSPredicate;
require Moof::Foundation::NSRegularExpression;

# Bytes, as opposed to text.
sub NSData ($bytes) {
    Carp::croak('moof: data must be a string of bytes') if !defined $bytes || ref $bytes || !utf8::downgrade($bytes, 1);
    return bless \$bytes, 'Moof::Foundation::NSData';
}

# A set of values, since Perl has no type for one.
sub NSSet { return bless [@_], 'Moof::Foundation::NSSet' }

# A key path as the argument of a %K. A string does the same there.
sub KeyPath ($path) { return bless \$path, 'Moof::Foundation::KeyPath' }

# The macOS releases that a predicate can behave as, oldest first, each as a hash.
sub releases { return @{ Moof::Native::decode(Moof::Native::releases_json()) } }

# compare:options:range: of NSString, which gives NSOrderedAscending, NSOrderedSame or NSOrderedDescending: -1, 0 or 1. The range is the part of the first string that is compared with all of the second.
sub compare ($first, $second, $options = undef, $range = undef) {
    return _call('string_compare', '"a":' . Moof::Native::string('the first string', $first) . ',"b":' . Moof::Native::string('the second string', $second) . ',"options":' . _options($options) . _range($range))->{result};
}

# The calls of NSRegularExpression and of comparing strings.
sub _call ($op, $members) {
    my $request = "{$members}";
    utf8::encode($request);
    my $text = Moof::Native::call_json($op, $request);
    # an escape for half of a surrogate pair, which the library writes for nothing else, and not a backslash before "ud83d"
    Moof::Foundation::FoundationError->throw({ code => 'string-half-pair', phase => 'evaluate', message => 'the answer has half of a surrogate pair, because the range begins or ends within one' })
        if $text =~ /(?<!\\)(?:\\\\)*\\ud[89a-f]/;
    my $response = Moof::Native::decode($text);
    my $error = $response->{error} or return $response;
    die "moof: $error->{message}\n" if $error->{code} eq 'internal-error';
    Moof::Foundation::FoundationError->throw($error);
}

# A negative number is the bits that it has, and the library says which of them it doesn't know.
sub _options ($options = undef) {
    return 0 if !defined $options;
    return sprintf '%u', 0 + Moof::Native::integer('options', $options);
}

sub _range ($range = undef) {
    return '' if !defined $range;
    Carp::croak('moof: a range must be [location, length]') if ref $range ne 'ARRAY' || @$range != 2;
    return ',"range":[' . join(',', map { Moof::Native::integer('a range', $_) } @$range) . ']';
}

# A value in the encoding of spec/foundation/wire.md.
sub _encode ($value, $depth) {
    # what the library reads, and what stops a list that contains itself
    Carp::croak('moof: a value nests too deep, or contains itself') if $depth > 128;
    return 'null' if !defined $value;

    my $ref = ref $value;
    if (!$ref) {
        return $value ? 'true' : 'false' if builtin::is_bool($value);
        return Moof::Native::quoted($value) if !builtin::created_as_number($value);
        if (B::svref_2object(\$value)->FLAGS & B::SVf_IOK()) {
            Carp::croak("moof: $value doesn't fit in 64 bits") if $value > 9_223_372_036_854_775_807;
            return "$value";
        }
        my $real = $value != $value ? 'NaN' : $value == 9**9**9 ? '+Inf' : $value == -9**9**9 ? '-Inf' : sprintf '%.17g', $value;
        return qq({"real":"$real"});
    }
    return '[' . join(',', map { _encode($_, $depth + 1) } @$value) . ']' if $ref eq 'ARRAY';
    return '{"dictionary":' . _named($value, $depth + 1) . '}' if $ref eq 'HASH';
    return '{"set":[' . join(',', map { _encode($_, $depth + 1) } @$value) . ']}' if $ref eq 'Moof::Foundation::NSSet';
    return '{"data":"' . MIME::Base64::encode_base64($$value, '') . '"}' if $ref eq 'Moof::Foundation::NSData';
    return $$value ? 'true' : 'false' if $ref eq 'JSON::PP::Boolean' || $ref eq 'Types::Serialiser::Boolean' || $ref eq 'SCALAR' && defined $$value && $$value =~ /\A[01]\z/;
    return '{"date":"' . _date($value) . '"}' if _is_date($value);
    Carp::croak("moof: a predicate can't use a $ref");
}

sub _named ($values, $depth) {
    return '{' . join(',', map { Moof::Native::quoted($_) . ':' . _encode($values->{$_}, $depth) } sort keys %$values) . '}';
}

# Time::Piece, DateTime and what is like them
sub _is_date { return Scalar::Util::blessed($_[0]) && $_[0]->can('epoch') }

sub _date ($date) {
    my $epoch = $date->epoch;
    my $seconds = POSIX::floor($epoch);
    my $nanoseconds = $date->can('nanosecond') ? $date->nanosecond : int(($epoch - $seconds) * 1e6 + 0.5) * 1000;
    my @date = gmtime $seconds;
    my $fraction = $nanoseconds ? sprintf('.%09d', $nanoseconds) : '';
    return sprintf '%04d-%02d-%02dT%02d:%02d:%02d%sZ', $date[5] + 1900, $date[4] + 1, @date[3, 2, 1, 0], $fraction;
}

# The object for a request, with the variables.
sub _variables ($variables = undef) {
    Carp::croak('moof: variables must be a hash reference') if ref $variables ne 'HASH';
    return _named($variables, 0);
}

sub _arguments ($arguments = undef) {
    Carp::croak('moof: the arguments must be an array reference') if ref $arguments ne 'ARRAY';
    return '[' . join(',', map { ref $_ eq 'Moof::Foundation::KeyPath' ? '{"keypath":' . Moof::Native::string('a key path', $$_) . '}' : '{"value":' . _encode($_, 0) . '}' } @$arguments) . ']';
}

1;

__END__

=encoding utf8

=head1 NAME

Moof::Foundation - NSPredicate, NSRegularExpression and compare:options: of Apple's Foundation

=head1 SYNOPSIS

    use Moof::Foundation qw(:all);

    my $p = NSPredicate->predicate_with_format('ram >= %@ AND name != $except', [32], release => '14.8.7');
    my @large = grep { $p->evaluate_with_object($_, { except => 'spare' }) } @macs;

    my $re = NSRegularExpression->new('(?<major>\d+)\.(\d+)');
    print $re->first_match_in_string('macOS 14.8')->text('major');    # 14

    print compare('10.9', '10.10', NSNumericSearch);    # -1

=head1 VALUES

Strings are characters, so decode what you read, and C<use utf8> if your source has more than ASCII in it.

A scalar that was made as a number is a number, and otherwise it is a string. Add 0 to a string to make it a number. C<7> is a whole number and C<7.5> is a real.

The results of comparisons, C<!!1> and C<!!0> are booleans, and C<1> and C<0> are numbers. Dates are L<Time::Piece>, L<DateTime> or anything else with a method C<epoch>. C<NSData($bytes)> is data and C<NSSet(@items)> is a set.

=cut
