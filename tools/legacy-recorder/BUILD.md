# Recording old releases

Old releases need a recorder built with old tools. The [README](README.md) has how to make a recording once you have one, on a Mac or a virtual machine with that release.

## Building the recorder

Foundation changes what it does depending on the SDK that a program was linked with. For example, on 10.6.8 a recorder built with the 10.4u SDK can't parse 19 predicates that one built with the 10.5 SDK can, and with the 10.5 one a boolean isn't equal to a number inside of two arrays, where it is with the 10.6 SDK. So use one which was linked with an SDK that is at least as new as the release you are recording. These are the ones that were used:

| Binary | Built on | Toolchain | Flags | Used on |
| --- | --- | --- | --- | --- |
| `recorder-i386-104` | 10.6.8 | Xcode 3.2 with the `TigerSupport` choice (10.4u SDK), gcc 4.0.1 build 5493 | `-arch i386 -isysroot /Developer/SDKs/MacOSX10.4u.sdk -mmacosx-version-min=10.4 ...` | 10.4.11 |
| `recorder-x86_64` | 10.6.8 | Xcode 3.2 (10.6.0 DVD), gcc 4.2.1 build 5646 | `-arch x86_64 -isysroot /Developer/SDKs/MacOSX10.5.sdk -mmacosx-version-min=10.5 -O1 -Wall -fobjc-exceptions -framework Foundation` | 10.5.8, and up to 10.9.5 for `apple-answers` |
| `recorder-x86_64-106` | 10.6.8 | The same | The same with `MacOSX10.6.sdk` and `10.6` | 10.6.8 |
| `recorder-x86_64-clang14` | macOS 12.7.6 | Apple clang 14, macOS 13.1 SDK | `-fno-objc-arc -mmacosx-version-min=10.9 -framework Foundation`, with 10.7 as the version for 10.7.5 to 10.9.5 | 10.7.5 to 12.7.6 |
| `recorder-arm64` | macOS 27.3 | Apple clang | `-fno-objc-arc -framework Foundation` | 27.0.1 and 27.3 |
| `recorder-sim-arm64` | macOS 27 | Apple clang, iOS 27.3 simulator SDK | [below](#recording-an-ios-simulator) | iOS 17.5 and 26.5 |

To see what depends on the SDK and not on the release, the same questions were asked on 27.3 with the SDK version in the recorder changed to older ones, from 10.4 to 27.2. An SDK that is older than what is in this table gives other answers:

| SDK | What is different |
| --- | --- |
| before 10.7 | A boolean isn't equal to a number inside of two collections, and arithmetic with `boolValue` works |
| before 10.10 | About 680 exceptions are worded differently, since a short string is an `__NSCFString` and not an `NSTaggedPointerString` |
| before 10.15 | Data prints as `<616263>` instead of `{length = 3, bytes = 0x616263}` |

From the 13.0 SDK on nothing changes.

10.4 doesn't have `-evaluateWithObject:substitutionVariables:`, so there the recorder substitutes the variables first and then evaluates. This means that a variable inside of a `SUBQUERY` can't be recorded on 10.4.

## Recording an iOS simulator

You need Xcode, and a device of the iOS release in it. `xcrun simctl list devices` has the ones that are there. Build the recorder for the simulator:

```sh
xcrun --sdk iphonesimulator clang -target arm64-apple-ios17.0-simulator -fno-objc-arc -framework Foundation -o recorder-sim tools/legacy-recorder/recorder.m
```

Then run it with `simctl spawn -s`, which doesn't need the device to be booted. The paths have to be absolute:

```sh
until xcrun simctl spawn -s DEVICE $PWD/recorder-sim $PWD/requests.plist $PWD/results.ndjson $PWD/info.txt; do :; done
```

`info.txt` has Foundation's version in it, which tells you the macOS release that this is the same as. The product version in it is that of your Mac and not of iOS, so `merge.py` doesn't look at it.
