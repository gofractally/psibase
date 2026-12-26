// THE WALKS' RULE FOR THE PAGE THAT IS NOT ON THE NETWORK (e2e/outside-page.mjs), RUN WITH THE UNIT TESTS: its own check,
// e2e/outside-page.selftest.mjs. It needs no browser, no chain and nothing that listens, and takes under a second.
// What it holds is said at its top; here it is only started, and every line it says red is shown.
import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "vitest";

const pkg = path.join(path.dirname(fileURLToPath(import.meta.url)), "..");

test("a walk's OUTSIDE_PAGE has no default, and one that is not https ends the walk before a browser is started (e2e/outside-page.selftest.mjs)", { timeout: 120_000 }, () => {
    const ran = spawnSync(process.execPath, [path.join(pkg, "e2e", "outside-page.selftest.mjs")], { cwd: pkg, encoding: "utf8" });
    const red = `${ran.stdout}${ran.stderr}`.split("\n").filter((line) => line.startsWith("FAIL "));
    expect({ red, status: ran.status }).toEqual({ red: [], status: 0 });
});
