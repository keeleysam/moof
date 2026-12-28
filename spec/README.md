# Specification

This directory has what the library is supposed to do, as data instead of code, along with the answers that were recorded from Apple's. There is a folder for each package:

| | What it holds |
| --- | --- |
| [`foundation/`](foundation/README.md) | NSPredicate and NSExpression, NSRegularExpression and comparing strings |
| `installerjs/versions.json` | Pairs of versions with what `system.compareVersions` of Installer JS says about them |

`tools/record-installerjs-versions.py` asks Installer JS about the versions.
