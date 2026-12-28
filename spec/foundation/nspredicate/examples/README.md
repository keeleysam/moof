# Example predicates

These are NSPredicate format strings that people really use, from documentation, test suites, Spotlight, Core Data and the unified log, plus a file of worked examples of our own. Each one has where it came from and what it is for. They are tested to see that the library parses them, and gives the result that the source says, if it says one. The exceptions are in `../example-differences.yml`.

## Format

There is one file for each source. `source:` describes it (`name`, `url`, `license`, `revision`, `retrieved`), and an entry may carry its own `source:` when a file gathers several.

Each entry has:

- `id`: unique across all of the files.
- `predicate`: the format string exactly as the source wrote it, including mistakes.
- `kind`: `docs`, `test-suite`, `core-data`, `spotlight`, `unified-log` or `other`.
- `purpose`: what the source says the predicate is for.
- `where`: where in the source it is.
- `valid`: what the source says about it, which can be wrong. It is `true` when the source presents it as a working predicate, `false` when it presents it as wrong (a negative test), and `unknown` otherwise.

And optionally:

- `object`: the object the source evaluates the predicate against.
- `variables`: substitution variables, by name.
- `args`: the format arguments, in order, each `{type, value}` with `type` one of `string`, `number`, `real`, `date`, `null`, `array` or `keypath` (a `%K` argument).
- `expect`: the result the source states or tests for that evaluation.
- `notes`: anything else worth knowing, such as "Same predicate as: ..." when several sources have the same predicate.

## Licenses

The predicates belong to their sources, and the license of each one is in the table below and in its file. Some are under open source licenses. Others are copyrighted text which is quoted here for testing, such as Apple's and Realm's documentation and NSHipster's article, which is CC BY-NC. They aren't part of any of the packages.

## Sources

| File | Entries | Source | License |
| --- | --- | --- | --- |
| `apple-predicate-guide.yml` | 81 | Apple Predicate Programming Guide (documentation archive) | copyright Apple Inc., quoted for testing |
| `apportable.yml` | 172 | apportable/Foundation tests/src/NSPredicateTests.m | none stated in the repository (Copyright (c) 2014 Apportable) |
| `cocotron.yml` | 16 | cjwl/cocotron testing/UnitTests/Predicate.m | MIT (Copyright (c) 2009 Johannes Fortmann) |
| `couchbase-lite.yml` | 58 | couchbase/couchbase-lite-ios NSPredicate query tests | Apache-2.0 |
| `darling.yml` | 147 | Darling (darlinghq/darling-foundation and darlinghq/darling-cocotron) tests | per entry |
| `nshipster.yml` | 34 | NSHipster, "NSPredicate" by Mattt | CC BY-NC (NSHipster.com), quoted for testing |
| `realm-cheatsheet.yml` | 33 | Realm, "NSPredicate Cheatsheet" (PDF) | copyright Realm Inc., quoted for testing |
| `realm.yml` | 317 | realm/realm-swift query tests | Apache-2.0 |
| `spotlight.yml` | 31 | GitHub code search: NSMetadataQuery predicates with kMDItem attributes | per entry |
| `third-party-libs.yml` | 99 | NSPredicate parsers and builders: test suites | per entry |
| `unified-log-apple.yml` | 29 | Apple: log(1), `log help predicates` and `log help shorthand` on macOS 27.0.1, Apple Technotes, Apple Platform Deployment and Apple Support | Apple copyright, quoted for testing |
| `unified-log-blogs.yml` | 87 | Mac admin and security blogs (per entry) | per entry |
| `unified-log-github-macadmin.yml` | 65 | GitHub code search: Mac admin and MDM repositories | per entry |
| `unified-log-github-security.yml` | 45 | GitHub code search: macOS security, DFIR and threat-hunting repositories | per entry |
| `unified-log-github.yml` | 47 | GitHub code search: general developer repositories | per entry |
| `unified-log-jamf.yml` | 30 | jamf/jamfprotect unified_log_filters | MIT |
| `winobjc.yml` | 53 | microsoft/WinObjC tests/unittests/Foundation | MIT |
| `worked-examples.yml` | 165 | Worked examples written for this project, answered by Foundation on macOS 27.3 | MIT |

18 files, 1509 entries.
