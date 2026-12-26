// WHAT A WALK'S RECORD OF ITS REQUESTS SAYS (e2e/request-record.mjs), RUN WITH THE UNIT TESTS: its own check,
// e2e/request-record.selftest.mjs. It needs no browser, no chain and nothing that listens, and takes under a second.
// What it holds is said at its top; here it is only started, and every line it says red is shown. (That each of its
// lines can turn red is another run, by hand: e2e/request-record.plants.mjs.)
import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "vitest";

const pkg = path.join(path.dirname(fileURLToPath(import.meta.url)), "..");

test("a walk's record of its requests tells no status, a status with no end, a worker's own script and the walk's own request apart (e2e/request-record.selftest.mjs)", { timeout: 120_000 }, () => {
    const ran = spawnSync(process.execPath, [path.join(pkg, "e2e", "request-record.selftest.mjs")], { cwd: pkg, encoding: "utf8" });
    const said = `${ran.stdout}${ran.stderr}`.split("\n");
    const red = said.filter((line) => line.startsWith("FAIL "));
    // (Its last line is its count: a run that stopped before it, or held nothing, is not a pass.)
    const count = /^(\d+) passed, (\d+) failed$/.exec(said.filter(Boolean).slice(-1)[0] ?? "");
    expect({ red, status: ran.status, toItsEnd: !!count && Number(count[1]) > 0 }).toEqual({ red: [], status: 0, toItsEnd: true });
});
