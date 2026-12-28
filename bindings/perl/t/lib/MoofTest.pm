package MoofTest;

use v5.36;
use Exporter 'import';
use FindBin;
use Test::More ();

our @EXPORT = qw($spec lines_of dies);

our $spec = "$FindBin::Bin/../../../spec";

# The strings that are first in each line of a file of JSON objects, which JSON::PP takes too long to read.
sub lines_of ($file, $each) {
    open my $in, '<:raw', $file or die "$file: $!";
    my %plain = ('"' => '"', '\\' => '\\', '/' => '/', b => "\b", f => "\f", n => "\n", r => "\r", t => "\t");
    while (my $line = <$in>) {
        my %line;
        while ($line =~ /\G[{,]"(\w+)":"([^"\\]*+(?:\\.[^"\\]*+)*+)"/gc) {
            my ($name, $text) = ($1, $2);
            $text =~ s/\\(?:u00([0-7][0-9a-f])|(["\\\/bfnrt])|(.))/defined $1 ? chr hex $1 : defined $2 ? $plain{$2} : die "an escape that isn't expected: $3"/ge if index($text, '\\') >= 0;
            $line{$name} = $text;
        }
        $each->(\%line);
    }
}

# What a block dies with.
sub dies :prototype(&) ($block) {
    return eval { $block->(); 1 } ? undef : $@;
}

binmode $_, ':encoding(UTF-8)' for Test::More->builder->output, Test::More->builder->failure_output;

1;
