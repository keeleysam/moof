// system.compareVersions of Installer JS, the JavaScript in a distribution package of macOS.
import { call, glue } from "./module.mjs";

/** Compares two version strings as system.compareVersions does: -1 if a comes before b, 0 if they are the same and 1 if a comes after b. */
export function compareVersions(a, b) {
  for (const [name, value] of [["a", a], ["b", b]]) {
    if (typeof value !== "string") throw new TypeError(`${name} must be a string`);
    if (!value.isWellFormed()) throw new RangeError(`${name} holds half of a surrogate pair, which isn't valid Unicode`);
  }
  const response = JSON.parse(call("call", glue.callJson, "installerjs_compare_versions", JSON.stringify({ a, b })));
  if (response.error) throw new Error(`moof: ${response.error.message}`);
  return response.result;
}
