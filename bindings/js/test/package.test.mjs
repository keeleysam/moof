import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import * as foundation from "../foundation.mjs";

test("the package has Foundation in ./foundation and nothing at its root", async () => {
  assert.equal(await import("@keeleysam/moof/foundation"), foundation);
  await assert.rejects(import("@keeleysam/moof"), { code: "ERR_PACKAGE_PATH_NOT_EXPORTED" });
});

test("Installer JS is in ./installerjs", async () => {
  const { compareVersions } = await import("@keeleysam/moof/installerjs");
  assert.equal(compareVersions("1.0", "1"), 0);
});

test("the files of the package are there", () => {
  const { files, exports } = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));
  for (const file of files) assert.ok(existsSync(new URL(`../${file}`, import.meta.url)), file);
  for (const file of Object.values(exports).flatMap((entry) => Object.values(entry))) assert.ok(files.includes(file.slice(2)), file);
});
