package Moof::InstallerJS;

use v5.36;

use Exporter 'import';
use Moof;

our @EXPORT_OK = ('compare_versions');

# Compares two version strings as system.compareVersions does: -1 if the first comes before the second, 0 if they are the same and 1 if it comes after.
sub compare_versions ($first, $second) {
    my $response = Moof::Native::call('installerjs_compare_versions', '"a":' . Moof::Native::string('the first version', $first) . ',"b":' . Moof::Native::string('the second version', $second));
    die "moof: $response->{error}{message}\n" if $response->{error};
    return $response->{result};
}

1;

__END__

=head1 NAME

Moof::InstallerJS - compare versions as the scripts in an installer package do

=head1 SYNOPSIS

    use Moof::InstallerJS qw(compare_versions);

    print compare_versions('10.9', '10.10');    # -1

=cut
