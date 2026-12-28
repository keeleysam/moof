# Foundation

| | What it holds |
| --- | --- |
| [`nspredicate/`](nspredicate/README.md) | NSPredicate and NSExpression: test cases, recordings of Apple's answers, the differences and the fixtures |
| `regular-expressions.ndjson` | Questions for NSRegularExpression with the answers of macOS 27.3 |
| `string-comparisons.ndjson` | The same for NSString's `compare:options:range:` |
| `messages.yml` | The code, level and text of every error and warning |
| [`wire.md`](wire.md) | The JSON format of values, requests and stored predicates |

## messages.yml

Each entry has a `code`, a `kind`, a `text` and a `level`, which is `error` or `warning`. Codes are part of the API, so don't change one. `spec-tool codes` turns them into constants for each language, and fails if one doesn't have a level. The kinds are:

- `syntax`: the predicate doesn't parse.
- `evaluation`: an error while evaluating a comparison. This is where NSPredicate would raise an exception.
- `fragment`: a piece of another message, such as the name of the token that a syntax error found. These don't have a level.
- `release`: something about the macOS release that was asked for, such as one that is too old or wasn't recorded, or a rule for it that the recordings don't fully confirm (`release-rule-unconfirmed`). `release-doesnt-parse`, `release-raises` and `release-crashes` are `evaluation` instead.
- `request`: something the library was given and can't read. This is a JSON request (`request-invalid`, with the details), or a stored predicate (`compiled-invalid`, `compiled-too-new`, `compiled-source-mismatch` and `compiled-too-large`). `bare-word` is a warning about a word of a format that isn't a key where somebody could have meant one. `compiled-not-cached` means that the library doesn't remember a predicate with that id, so you have to send its encoding.
- `foundation`: something that NSRegularExpression or the comparison of strings can't answer, such as an invalid pattern.
- `internal`: a bug in this library (`internal-error`), such as a panic caught at the JSON entry point.

The text is a template. `{name}` is replaced by the value, `{name:q}` by the value quoted like Go's `strconv.Quote` does it, and `{name:qr}` by its first character quoted like `strconv.QuoteRune`. Names are lowercase letters and `_`. Any other brace is just text, so `{1, 5}` stays as it is.

This quoting puts the value in double quotes, or single quotes for a character, and escapes `\` and the quote itself with a backslash, `\a \b \f \n \r \t \v` by letter, other bytes below 0x20 and 0x7F as `\x..`, and characters that aren't printable (Unicode categories other than letters, marks, numbers, punctuation and symbols, except the ASCII space) as `\u....` or `\U........`. Everything else, including non-ASCII letters, stays as it is.

## regular-expressions.ndjson and string-comparisons.ndjson

These have a question on each line, in the [form of the wire](wire.md#regular-expressions-and-strings), with what a Mac with macOS 27.3 answered. `tools/compare-apple/run.sh --record` makes the questions, asks the Mac and writes the files. Every language that has these classes gives exactly the same responses. If the library would answer something else than the Mac, nothing is written.
