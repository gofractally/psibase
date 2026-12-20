// THE FAULTS session-life.mjs IS HELD AGAINST: each is ONE change in the Supervisor page's source (no switch, no
// changed API), built into a package of its own and installed on the keeper's chain in place of the tree's; the walk
// must then fail at the steps named here, with the words named here, and at no other step.
//
//   node session-life-faults.mjs list
//   node session-life-faults.mjs plant <fault>      writes the fault into the source (refused unless the file is as committed)
//   node session-life-faults.mjs unplant <fault>    puts the line back (refused unless the file is the planted one)
//   [ENGINE=webkit] node session-life-faults.mjs run <fault>
//                                                   runs the walk to its end (GO_ON=1) and judges it: exit 0 only if
//                                                   it failed at the fault's steps, in the fault's words, and at no other
//
// BETWEEN `plant` AND `run` the page is built and installed, by whoever has the build's tools (not from here): the
// Supervisor page (`yarn build` in packages/user/Supervisor/ui), packed as the tree's Supervisor package is, and
// `node packages/system/MultiAuth/ui/e2e/chain-ask.mjs install <that package> --reinstall`. `unplant` comes right
// after the build: the source is the fault's only for as long as the build takes. After the last `run` the tree's own
// package is installed again.
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const tree = path.resolve(here, "../../../../..");
const SRC = "packages/user/Supervisor/ui/src";
const FAULTS = {
    "arrive-30-days": {
        what: "arrive.ts asks for the host's cookie for a fixed 30 days again, whatever the token says",
        file: `${SRC}/arrive.ts`,
        from: 'body: JSON.stringify({ name: "SESSION", value: session.access_token, maxAge, httpOnly: true }),',
        to: 'body: JSON.stringify({ name: "SESSION", value: session.access_token, maxAge: 30 * 24 * 3600, httpOnly: true }),',
        steps: [2, 7],
        words: /MORE than its token has left/,
    },
    "reader-refuses": {
        what: "host/token-reader.ts has its comparison turned round: a LIVE token is called run out, and the direct reader answers nothing",
        file: `${SRC}/host/token-reader.ts`,
        from: 'if (exp - EXPIRY_MARGIN_SECS <= now / 1000) return { why: "the token has expired" };',
        to: 'if (exp - EXPIRY_MARGIN_SECS >= now / 1000) return { why: "the token has expired" };',
        steps: [3, 5],
        words: /THE DIRECT READER HAD NO ANSWER.*the token is read the legacy way \(the token has expired\)/,
    },
};

const [cmd, name] = process.argv.slice(2);
const fault = FAULTS[name];
if (cmd === "list") {
    for (const [id, f] of Object.entries(FAULTS)) console.log(`${id}: ${f.what} (${f.file}); the walk fails at ${f.steps.join(" and ")}`);
} else if ((cmd === "plant" || cmd === "unplant") && fault) {
    const file = path.join(tree, fault.file);
    const text = fs.readFileSync(file, "utf8");
    const [have, want] = cmd === "plant" ? [fault.from, fault.to] : [fault.to, fault.from];
    if (text.split(have).length !== 2) {
        console.error(`${cmd}: ${fault.file} does not hold exactly one "${have}": nothing was written`);
        process.exit(1);
    }
    // (Planted only into the file as committed; taken out only if that leaves the file as committed.)
    const committed = execFileSync("git", ["-C", tree, "show", `HEAD:${fault.file}`], { encoding: "utf8", maxBuffer: 64 << 20 });
    if ((cmd === "plant" ? text : text.replace(have, want)) !== committed) {
        console.error(`${cmd}: ${fault.file} differs from the committed file by more than this fault: nothing was written`);
        process.exit(1);
    }
    fs.writeFileSync(file, text.replace(have, want));
    console.log(`${cmd === "plant" ? "planted" : "taken out"}: ${name} (${fault.file})`);
} else if (cmd === "run" && fault) {
    const run = spawnSync(process.execPath, [path.join(here, "session-life.mjs")], { encoding: "utf8", env: { ...process.env, GO_ON: "1" }, maxBuffer: 64 << 20 });
    const out = `${run.stdout}${run.stderr}`;
    process.stdout.write(out);
    const lines = out.split("\n").map((line) => /^(ok|FAIL)\s+\[[^\]]*\] (\d+)\. (.*)$/.exec(line)).filter(Boolean);
    const failed = lines.filter((m) => m[1] === "FAIL").map((m) => Number(m[2]));
    const passed = lines.filter((m) => m[1] === "ok").map((m) => Number(m[2]));
    const inWords = lines.filter((m) => m[1] === "FAIL" && fault.words.test(m[3])).map((m) => Number(m[2]));
    const same = (a, b) => a.length === b.length && a.every((n, i) => n === b[i]);
    const others = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11].filter((n) => !fault.steps.includes(n));
    const right = same(failed, fault.steps) && same(inWords, fault.steps) && same(passed, others) && !/FAIL the walk itself/.test(out);
    console.log(
        `${right ? "held" : "NOT HELD"}: with ${name} planted the walk failed at ${failed.join(", ") || "no step"} (${inWords.length} of them in the fault's words) and passed ${passed.join(", ") || "no step"}; it has to fail at ${fault.steps.join(", ")} and pass ${others.join(", ")}`,
    );
    process.exit(right ? 0 : 1);
} else {
    console.error("usage: see the top of this file");
    process.exit(2);
}
