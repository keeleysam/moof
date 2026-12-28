# Security

If you find a security problem in moof, please report it privately with "Report a vulnerability" on the [Security tab](https://github.com/keeleysam/moof/security), and not in a public issue. Add the language and version you use, and the predicate, pattern or data that causes it.

That is for anything where a predicate, a pattern or the data can:

- crash your program, where the docs don't say that it can
- read or write memory that it shouldn't
- get past one of the [limits](docs/limits.md)

A predicate or pattern can take a long time, and nothing in moof stops that. [Limits and performance](docs/limits.md) has what to do about it.

A different answer than Apple's is a normal [issue](https://github.com/keeleysam/moof/issues), and a security problem in Apple's own software goes to [Apple](https://security.apple.com).

Fixes go into the newest version.
