use v5.36;
use ExtUtils::MakeMaker;
use File::Spec;
use FindBin;

# The C library is built from the Rust code in this checkout, and becomes part of the module.
my $rust = File::Spec->rel2abs('../../rust', $FindBin::Bin);
my $target = $ENV{CARGO_TARGET_DIR} || "$rust/target";
die "This only builds on macOS and Linux.\n" if $^O eq 'MSWin32';
{
    chdir $rust or die "$rust: $!";
    system(qw(cargo build -q --locked --release -p moof-ffi-c)) == 0 or die "cargo couldn't build the library\n";
    chdir $FindBin::Bin or die "$FindBin::Bin: $!";
}

WriteMakefile(
    NAME => 'Moof',
    AUTHOR => 'Samuel Keeley',
    ABSTRACT => 'Know what Apple will say: NSPredicate, NSRegularExpression and version comparison',
    VERSION_FROM => 'lib/Moof.pm',
    LICENSE => 'mit',
    MIN_PERL_VERSION => '5.036',
    INC => "-I$rust/ffi-c/include",
    MYEXTLIB => "$target/release/libmoof_c.a",
    LIBS => $^O eq 'linux' ? ['-lpthread -ldl -lm'] : [''],
    META_MERGE => { 'meta-spec' => { version => 2 }, resources => { repository => { type => 'git', url => 'https://github.com/keeleysam/moof.git', web => 'https://github.com/keeleysam/moof' } } },
);
