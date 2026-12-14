// A WALK THAT NEEDS ffmpeg OR ffprobe, ON A MACHINE WITHOUT THEM, MUST NOT LOOK LIKE A WALK THAT PASSED: one plain
// line, "FAILED TO RUN", and an exit that is not 0. Run here with a PATH that holds node and nothing else.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const bare = fs.mkdtempSync(path.join(os.tmpdir(), "psitube-no-tools-"));
fs.symlinkSync(process.execPath, path.join(bare, "node"));
const walk = (file, folder, more = {}) => spawnSync(process.execPath, [path.join(here, file), ...(file === "page.mjs" ? [""] : []), folder], { encoding: "utf8", env: { PATH: bare, HOME: os.homedir(), ...more } });
const failedToRun = (ran, tool) => {
    assert.equal(ran.status, 3, ran.stdout + ran.stderr);
    const lines = ran.stdout.trim().split("\n");
    assert.equal(lines.length, 1, ran.stdout);
    assert.match(lines[0], new RegExp(`^FAILED TO RUN: this walk needs .*${tool}.* not there\\. Nothing was tested\\.$`));
    assert.doesNotMatch(ran.stdout, /all passed|^ok /m);
};

// THE FAULTS: the check left out (the walk then throws somewhere, or, with its files already made, goes on); the
// line said but the exit 0; the walk's files there, so that only the reading program is missing.
test("no ffmpeg and no files: the cutter's walk and the page's walk say FAILED TO RUN and end with 3", () => {
    const empty = fs.mkdtempSync(path.join(os.tmpdir(), "psitube-no-files-"));
    failedToRun(walk("cut.mjs", empty), "ffprobe");
    failedToRun(walk("page.mjs", empty, { PLAYWRIGHT_CORE: path.join(bare, "none") }), "ffmpeg");
    assert.deepEqual(fs.readdirSync(empty), []);
});

test("the files are there but ffprobe is not: the cutter's walk still cannot run, and says so", () => {
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), "psitube-files-"));
    const { FILES } = JSON.parse(spawnSync(process.execPath, ["--input-type=module", "-e", `import { FILES } from ${JSON.stringify(path.join(here, "cut-fixtures.mjs"))}; console.log(JSON.stringify({ FILES: Object.keys(FILES) }))`], { encoding: "utf8" }).stdout);
    for (const name of FILES) fs.writeFileSync(path.join(folder, name), "");
    failedToRun(walk("cut.mjs", folder), "ffprobe");
});
