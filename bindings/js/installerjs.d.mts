/**
Compares two version strings as `system.compareVersions` of Installer JS does: -1 if `a` comes before `b`, 0 if they are the same and 1 if `a` comes after `b`. The rules are not those of `NSNumericSearch`.

Throws TypeError for what isn't a string, RangeError for a string with half of a surrogate pair, and a plain Error when the library itself fails.
*/
export function compareVersions(a: string, b: string): -1 | 0 | 1;
