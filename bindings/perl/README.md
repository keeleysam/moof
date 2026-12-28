# moof for Perl

NSPredicate, NSRegularExpression and the comparisons of strings and versions, with the answers that Apple's own code would give. It needs Perl 5.36 or newer on macOS or Linux, a C compiler and [Rust](https://rustup.rs). It isn't on CPAN, so you build it from a checkout:

```sh
cd bindings/perl
perl Makefile.PL
make
make test
make install
```

The Perl that comes with macOS is too old.

```perl
use v5.36;
use Moof::Foundation qw(:all);
use Moof::InstallerJS qw(compare_versions);

my @macs = ({ name => 'a', ram => 16 }, { name => 'b', ram => 64 });
my $p = NSPredicate->predicate_with_format('ram >= %@ AND name != $except', [32], release => '14.8.7');
say $_->{name} for grep { $p->evaluate_with_object($_, { except => 'spare' }) } @macs;    # b

say NSRegularExpression->new('(?<major>\d+)\.(\d+)')->first_match_in_string('macOS 14.8')->text('major');    # 14

say compare('1.0', '1', NSNumericSearch);    # 1, which is NSOrderedDescending
say compare_versions('1.0', '1');    # 0
```

A predicate that can't be made or can't answer dies with an object, which has a `code`, a `phase` and a `message`. `perldoc Moof::Foundation` says which Perl values become which of NSPredicate's.

It can't build a predicate from its parts, take one apart or evaluate many at once. The names are those of Python, and [the documentation](../../docs/predicates.md) has what everything does.
