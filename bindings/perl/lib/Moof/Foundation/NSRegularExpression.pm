use v5.36;

# A pattern that has been checked, which behaves as on macOS 27.3.
#
# A method takes all of the string, or the part of it that a range names, which is [location, length] in UTF-16 units. A range outside of the string is a FoundationError, where Apple's raises an exception.
package Moof::Foundation::NSRegularExpression;

use Carp ();
use Scalar::Util ();
use Moof;

# initWithPattern:options:error:. A pattern that isn't a regular expression dies with a FoundationError with the code "regex-invalid".
sub new ($class, $pattern, $options = undef) {
    my $members = '"pattern":' . Moof::Native::string('the pattern', $pattern) . ',"options":' . Moof::Foundation::_options($options);
    my $info = Moof::Foundation::_call('regex_info', $members);
    return bless { members => $members, pattern => "$pattern", options => $options || 0, groups => $info->{groups}, names => $info->{names} }, $class;
}

# regularExpressionWithPattern:options:error:.
sub regular_expression_with_pattern { my $class = shift; return $class->new(@_) }

# escapedPatternForString:, a pattern that matches the string itself.
sub escaped_pattern_for_string ($class, $string) {
    return Moof::Foundation::_call('regex_escape', '"string":' . Moof::Native::string('the string', $string))->{string};
}

# escapedTemplateForString:, a template that puts in the string itself.
sub escaped_template_for_string ($class, $string) {
    return Moof::Foundation::_call('regex_escape', '"string":' . Moof::Native::string('the string', $string) . ',"template":true')->{string};
}

sub pattern { $_[0]{pattern} }
sub options { $_[0]{options} }
sub number_of_capture_groups { $_[0]{groups} }

# matchesInString:options:range:, every match from the first to the last.
sub matches_in_string ($self, $string, $options = undef, $range = undef) {
    return $self->_matches($string, $options, $range, '');
}

# firstMatchInString:options:range:. undef if nothing matches.
sub first_match_in_string ($self, $string, $options = undef, $range = undef) {
    return +($self->_matches($string, $options, $range, ',"limit":1'))[0];
}

# rangeOfFirstMatchInString:options:range:. The location is NSNotFound if nothing matches.
sub range_of_first_match_in_string {
    my $match = first_match_in_string(@_);
    return $match ? $match->range : [Moof::Foundation::NSNotFound(), 0];
}

# numberOfMatchesInString:options:range:.
sub number_of_matches_in_string { return Moof::Foundation::_call('regex_count', _request(@_))->{count} }

# stringByReplacingMatchesInString:options:range:withTemplate:. In a template $1 is the text of the first group, and \ takes the next character as it is.
sub string_by_replacing_matches_in_string ($self, $string, $options, $range, $template) {
    return Moof::Foundation::_call('regex_replace', $self->_request($string, $options, $range) . ',"template":' . Moof::Native::string('the template', $template))->{string};
}

# replacementStringForResult:inString:offset:template:, the template filled in for one match. The offset is added to the positions of the result, for a string that has changed before the match since it was matched.
sub replacement_string_for_result ($self, $result, $string, $offset, $template) {
    Carp::croak('moof: the result must be an NSTextCheckingResult') if !Scalar::Util::blessed($result) || !$result->isa('Moof::Foundation::NSTextCheckingResult');
    return Moof::Foundation::_call('regex_replacement', "$self->{members},\"string\":" . Moof::Native::string('the string', $string) . ',"match":[' . join(',', @{ $result->{ranges} }) . '],"offset":' . Moof::Native::integer('the offset', $offset || 0) . ',"template":' . Moof::Native::string('the template', $template))->{string};
}

sub _request ($self, $string, $options = undef, $range = undef) {
    return "$self->{members},\"string\":" . Moof::Native::string('the string', $string) . ',"matchingOptions":' . Moof::Foundation::_options($options) . Moof::Foundation::_range($range);
}

sub _matches ($self, $string, $options, $range, $more) {
    my $matches = Moof::Foundation::_call('regex_matches', $self->_request($string, $options, $range) . $more)->{matches};
    # The results share the string in UTF-16, which is what the positions count, and it is only made if a text is asked for.
    my $units = { string => "$string" };
    return map { bless { ranges => $_, names => $self->{names}, units => $units }, 'Moof::Foundation::NSTextCheckingResult' } @$matches;
}

# One match of a regular expression. A range is [location, length].
package Moof::Foundation::NSTextCheckingResult;

use Encode ();

# The range of the whole match.
sub range { $_[0]->range_at_index(0) }

# numberOfRanges: one for the whole match and one for each group.
sub number_of_ranges { @{ $_[0]{ranges} } / 2 }

# rangeAtIndex:, the range of a group, and of the whole match for 0. The location is NSNotFound for a group that took no part.
sub range_at_index ($self, $index) {
    Carp::croak("moof: there is no range $index") if $index !~ /\A[0-9]+\z/ || $index >= $self->number_of_ranges;
    my ($location, $length) = @{ $self->{ranges} }[2 * $index, 2 * $index + 1];
    return [$location < 0 ? Moof::Foundation::NSNotFound() : $location, $length];
}

# rangeWithName:, the range of the group with that name. The location is NSNotFound if there is no such group, or if it took no part.
sub range_with_name ($self, $name) {
    my $index = $self->{names}{$name};
    return defined $index ? $self->range_at_index($index) : [Moof::Foundation::NSNotFound(), 0];
}

# The text of a group by its number or its name, and of the whole match without one. It is an extra, which Apple's doesn't have. undef for a group that isn't there or took no part, and for a range that starts or ends in the middle of a character.
sub text ($self, $group = undef) {
    $group = 0 if !defined $group;
    $group = $self->{names}{$group} if $group !~ /\A[0-9]+\z/;
    return undef if !defined $group || $group >= $self->number_of_ranges;
    my ($location, $length) = @{ $self->{ranges} }[2 * $group, 2 * $group + 1];
    return undef if $location < 0;
    my $units = $self->{units};
    $units->{utf16} = Encode::encode('UTF-16LE', $units->{string}) if !defined $units->{utf16};
    my $part = substr $units->{utf16}, 2 * $location, 2 * $length;
    return scalar eval { local $SIG{__DIE__}; Encode::decode('UTF-16LE', $part, Encode::FB_CROAK()) };
}

1;
