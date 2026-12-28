package Moof::Foundation::NSPredicate;

use v5.36;

use Carp ();
use Scalar::Util ();
use Moof;

use overload
    '""' => sub { $_[0]->predicate_format },
    'eq' => \&_same,
    '==' => \&_same,
    'ne' => sub { !_same(@_) },
    '!=' => sub { !_same(@_) },
    'bool' => sub { 1 };

# The library never remembers a longer one, so it is sent as it is.
use constant REMEMBERED_BYTES => 1 << 20;

# predicateWithFormat:argumentArray:. The option release is a macOS release by its name, build or version, such as "10.9", and the default is the newest.
sub predicate_with_format ($class, $format, $arguments = undef, %options) {
    my $release = _release(delete $options{release});
    Carp::croak('moof: there is no option ' . join ', ', sort keys %options) if %options;
    return _made('compile', '"format":' . Moof::Native::string('format', $format) . ',"arguments":' . Moof::Foundation::_arguments($arguments || []) . $release);
}

# predicateWithValue:, which answers the value for every object.
sub predicate_with_value ($class, $value, %options) {
    return $class->predicate_with_format($value ? 'TRUEPREDICATE' : 'FALSEPREDICATE', [], %options);
}

# Reads what to_json gave, here or in another language. This is safe with text that you don't trust.
sub from_json ($class, $text) {
    return _made('decode', '"compiled":' . Moof::Native::string('text', $text));
}

# The full name of the macOS release that this behaves as. If you asked for another one, there is a warning about it.
sub release { $_[0]{release} }

# The warnings from making this predicate, each a hash with a code and a message.
sub warnings { @{ $_[0]{warnings} } }

# evaluateWithObject:substitutionVariables:. An object is a hash reference, or any other value. The options are now, a date for now(), and random, the seed for random() and randomn:, with which they give the same numbers each time.
#
# Dies with a PredicateEvaluationError where NSPredicate would raise an exception.
sub evaluate_with_object {
    my $response = _evaluate(@_);
    _throw($response) if $response->{error};
    return !!$response->{result};
}

# The same as a hash with the result, the warnings of the evaluation and the release, and with the error in it rather than thrown.
sub evaluate_detailed {
    my $response = _evaluate(@_);
    return {
        result => $response->{error} ? undef : !!$response->{result},
        error => $response->{error} ? _error($response) : undef,
        warnings => $response->{warnings} || [],
        release => $response->{release},
    };
}

# predicateWithSubstitutionVariables:.
sub predicate_with_substitution_variables ($self, $variables = undef) {
    return _made('with_substitution_variables', qq("compiled":$self->{encoding},"variables":) . Moof::Foundation::_variables($variables));
}

# The predicate as another macOS release reads it, or the newest without one.
sub with_release ($self, $release = undef) {
    return _made('with_release', qq("compiled":$self->{encoding}) . _release($release));
}

# predicateFormat, the text that NSPredicate has for this on its release. It can't always be parsed again.
sub predicate_format ($self) {
    my $response = $self->_call('predicate_format', '', '');
    _throw($response) if $response->{error};
    return $response->{format};
}

# isEqual:, by which 1 and 1.0 are the same. With == and eq they have to have the same format, arguments and release.
sub is_equal ($self, $other) {
    Carp::croak('moof: this can only be compared with an NSPredicate') if !_is_predicate($other);
    my $response = Moof::Native::call('is_equal', qq("a":$self->{encoding},"b":$other->{encoding}));
    _throw($response) if $response->{error};
    return !!$response->{result};
}

# The predicate as JSON text, to store or to give to another language.
sub to_json { $_[0]{encoding} }

sub _is_predicate { return Scalar::Util::blessed($_[0]) && $_[0]->isa(__PACKAGE__) }

sub _same ($self, $other, @) {
    return !!(_is_predicate($other) && $self->{key} eq $other->{key});
}

sub _release ($release = undef) {
    return defined $release ? ',"release":' . Moof::Native::string('release', $release) : '';
}

sub _made ($op, $members) {
    my $response = Moof::Native::call($op, $members);
    _throw($response) if $response->{error};
    return bless {
        encoding => $response->{compiled},
        id => length $response->{compiled} <= REMEMBERED_BYTES ? qq({"id":"$response->{derived}{id}"}) : undef,
        key => $response->{derived}{key},
        release => $response->{release},
        warnings => $response->{warnings} || [],
    }, __PACKAGE__;
}

sub _error ($response) {
    my $class = $response->{error}{phase} eq 'evaluate' ? 'Moof::Foundation::PredicateEvaluationError' : 'Moof::Foundation::PredicateParseError';
    return $class->_new($response->{error}, @{ $response->{warnings} || [] });
}

sub _throw { die _error($_[0]) }

sub _evaluate ($self, $object = undef, $variables = undef, %options) {
    my ($now, $random) = delete @options{qw(now random)};
    Carp::croak('moof: there is no option ' . join ', ', sort keys %options) if %options;
    my $members = ',"object":' . Moof::Foundation::_encode($object, 0);
    $members .= ',"variables":' . Moof::Foundation::_variables($variables) if defined $variables;
    if (defined $now) {
        Carp::croak('moof: now must be a date') if !Moof::Foundation::_is_date($now);
        $members .= ',"now":"' . Moof::Foundation::_date($now) . '"';
    }
    if (defined $random) {
        Carp::croak('moof: random must be from 0 to 2**64 - 1') if ref $random || $random !~ /\A[0-9]{1,20}\z/ || length $random == 20 && $random gt '18446744073709551615';
        $members .= qq(,"random":"$random");
    }
    return $self->_call('evaluate', $members, ',"remember":true');
}

# Calls with the id that the library remembers the predicate by, and with all of it where it doesn't anymore.
sub _call ($self, $op, $members, $remember) {
    if (defined $self->{id}) {
        my $response = Moof::Native::call($op, qq("compiled":$self->{id}$members));
        return $response unless $response->{error} && $response->{error}{code} eq 'compiled-not-cached';
        $members .= $remember;
    }
    return Moof::Native::call($op, qq("compiled":$self->{encoding}$members));
}

1;
