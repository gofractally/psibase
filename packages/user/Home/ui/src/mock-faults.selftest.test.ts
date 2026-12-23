// THE FAULT RUNS' OWN CHECK (e2e/mock-faults.selftest.mjs), RUN WITH THE UNIT TESTS. It needs no browser, no build of
// a page, no chain and no node (every build and every walk in it is a stand-in), and takes some ten seconds. What it
// holds is said at its top; here it is only started, and every line it says red is shown.
import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "vitest";

const pkg = path.join(path.dirname(fileURLToPath(import.meta.url)), "..");

test("the fault runs never take a build that failed as built (e2e/mock-faults.selftest.mjs)", { timeout: 300_000 }, () => {
    const ran = spawnSync(process.execPath, [path.join(pkg, "e2e", "mock-faults.selftest.mjs")], { cwd: pkg, encoding: "utf8" });
    const red = `${ran.stdout}${ran.stderr}`.split("\n").filter((line) => line.startsWith("FAIL "));
    expect({ red, status: ran.status }).toEqual({ red: [], status: 0 });
});
