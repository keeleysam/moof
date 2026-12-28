use v5.36;

# An error that the library reports. It has a code, which is one of those in spec/foundation/messages.yml, such as "regex-invalid", the phase where it happened, which is "request", "release", "parse" or "evaluate", and the parts of the message in values. Something that can't be given to the library dies with a plain message instead.
package Moof::Foundation::FoundationError;

use overload '""' => sub { $_[0]->message . " at $_[0]{file} line $_[0]{line}.\n" }, bool => sub { 1 }, fallback => 1;

sub throw ($class, $error, @warnings) {
    die $class->_new($error, @warnings);
}

sub _new ($class, $error, @warnings) {
    my $level = 0;
    $level++ while (caller $level)[0] =~ /\AMoof\b/;
    my (undef, $file, $line) = caller $level;
    return bless { %$error, warnings => \@warnings, file => $file, line => $line }, $class;
}

sub code { $_[0]{code} }
sub phase { $_[0]{phase} }
sub message { $_[0]{message} }
sub values { $_[0]{values} || {} }

# An error for a predicate. The position is where in the format it is, in characters from 0, or undef.
package Moof::Foundation::PredicateError;
our @ISA = ('Moof::Foundation::FoundationError');

sub position { $_[0]{position} }
sub warnings { @{ $_[0]{warnings} } }

# A predicate that couldn't be made.
package Moof::Foundation::PredicateParseError;
our @ISA = ('Moof::Foundation::PredicateError');

# A predicate that couldn't answer, where NSPredicate would raise an exception.
package Moof::Foundation::PredicateEvaluationError;
our @ISA = ('Moof::Foundation::PredicateError');

1;
