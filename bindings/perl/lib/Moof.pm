package Moof;

use v5.36;

our $VERSION = '0.1.0';

require XSLoader;
XSLoader::load('Moof', $VERSION);

package Moof::Native;    # what the other modules share, which isn't for others to use

use Carp ();
use JSON::PP ();

# so that croak names the line of the caller
$Carp::Internal{$_}++ for qw(Moof::Native Moof::InstallerJS Moof::Foundation), map { "Moof::Foundation::$_" } qw(NSPredicate NSRegularExpression NSTextCheckingResult);

my $json = JSON::PP->new->utf8->max_depth(100_000);

sub decode { $json->decode($_[0]) }

# The response to a call, whose members are JSON in characters. A bug in the library dies.
sub call ($op, $members) {
    my $request = "{$members}";
    utf8::encode($request);
    my $response = decode(call_json($op, $request));
    die "moof: $response->{error}{message}\n" if $response->{error} && $response->{error}{code} eq 'internal-error';
    return $response;
}

# The JSON of characters.
sub quoted ($text) {
    Carp::croak('moof: a string has a surrogate or a character that Unicode does not have') if $text =~ /[^\x{0}-\x{D7FF}\x{E000}-\x{10FFFF}]/;
    $text =~ s/(["\\\x00-\x1f])/sprintf '\\u%04x', ord $1/ge;
    return qq("$text");
}

sub string ($name, $value) {
    Carp::croak("moof: $name must be a string") if !defined $value || ref $value && !overload::Method($value, '""');
    return quoted("$value");
}

sub integer ($name, $value) {
    Carp::croak("moof: $name must be a whole number") if !defined $value || ref $value || $value !~ /\A-?[0-9]+\z/;
    return "$value";
}

1;

__END__

=encoding utf8

=head1 NAME

Moof - know what Apple will say

=head1 SYNOPSIS

    use Moof::Foundation qw(:all);

    my $p = NSPredicate->predicate_with_format('os_vers BEGINSWITH %@', ['14.']);
    print "yes\n" if $p->evaluate_with_object({ os_vers => '14.8.7' });

=head1 DESCRIPTION

It has NSPredicate, NSRegularExpression and the comparison of strings in L<Moof::Foundation>, and the comparison of versions of Installer JS in L<Moof::InstallerJS>. They give the answers that Apple's own code would, on macOS, Linux and Windows. It isn't made by Apple or affiliated with it.

L<https://github.com/keeleysam/moof> has the documentation.

=head1 LICENSE

MIT. It has code from others in it, whose licenses are in THIRD-PARTY-NOTICES.txt.

=cut
