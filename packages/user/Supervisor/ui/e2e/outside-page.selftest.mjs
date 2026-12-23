// THE PAGE THAT IS NOT ON THE NETWORK (./outside-page.mjs): WHAT OUTSIDE_PAGE MAY BE, CHECKED WITHOUT A BROWSER, A
// CHAIN, OR ANYTHING THAT LISTENS.
//
// I. THE RULE (`outsidePage`), asked directly:
//   1. NOT SET, and 2. set to nothing but spaces: no address and no refusal; it says that there is no default;
//   3. A PLAIN-http ADDRESS: refused, by what was set, with how the page is to be served;
//   4. AN https ADDRESS: the address, as a browser reads it;
//   5. NOT AN ADDRESS: refused, as not an address;
//   6. AN ADDRESS OF ANOTHER KIND (ws:, file:, http: in capitals): refused, each.
//
// II. WHY THE PARTS THAT NEED THE PAGE ARE NOT WALKED (`outsideLacking`), handed a stand-in for what asks an address:
//   7. not set: the reason, and nothing is asked;  8. an https address that answers: no reason, asked once, there;
//   9. one that answers badly, and 10. one that does not answer: the reason, with the address;
//   11. a refused one (a walk that went on all the same): the refusal, and nothing is asked.
//
// III. WHAT A WALK ASKS BEFORE IT LOADS ANYTHING (`outsidePageOrEnd`), in a process of its own:
//   12. not set, and 13. an https address: the process goes on, with what the rule gave;
//   14. a plain-http address: THE PROCESS ENDS THERE WITH 2, says the walk's name and why, and does nothing after.
//
// IV. THE TWO WALKS THEMSELVES (./flows.mjs, ./partition.mjs), each started as it is, in a process of its own, with a
// stand-in for the browser's program that writes down that it was started (CHROME), and no chain:
//   15.-18. with a plain-http OUTSIDE_PAGE, and with one that is not an address: the run ends with 2, says its own
//   name and why, prints nothing else, AND NO BROWSER WAS STARTED.
//
// NOT HELD HERE (they need a chain, and an https page that is not on it): that the parts of the two walks that need
// the page are walked with one, and are NOT WALKED, and said, without one.
//
//       node e2e/outside-page.selftest.mjs
// Its run folder is removed when it ends: passed, failed or told to end.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { outsideLacking, outsidePage } from "./outside-page.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const folder = fs.mkdtempSync(path.join(os.tmpdir(), "outside-page-selftest-"));
const tidy = () => fs.rmSync(folder, { recursive: true, force: true });
for (const [signal, number] of [["SIGINT", 2], ["SIGTERM", 15], ["SIGHUP", 1]])
    process.on(signal, () => {
        tidy();
        process.exit(128 + number);
    });

/** The cases, in order: `body(check, n)` says each thing it holds through `check(ok, what, found)`. */
const cases = [];
const add = (name, body) => void cases.push({ name, body });
/** Only this is said, and it is words. */
const only = (got, key) => Object.keys(got).length === 1 && typeof got[key] === "string" && got[key] !== "";
const SERVED = /served over https, on a host name that is not the network's, with a leaf of the rig's own CA/;
const HTTP = "http://127.0.0.1:9911/";
const ADDRESS = "https://outside.example:9911/";

// ------------------------------------------------------------------ I: the rule
add("OUTSIDE_PAGE is not set", (check) => {
    const got = outsidePage(undefined);
    check(only(got, "unset"), "there is no address, and nothing is refused", got);
    check(/is not set/.test(got.unset ?? "") && /there is no default/.test(got.unset ?? ""), "it says that it is not set, and that there is no default", got);
});
add("OUTSIDE_PAGE is set to nothing but spaces", (check) => {
    const got = outsidePage("  ");
    check(only(got, "unset") && /is not set/.test(got.unset), "as where it is not set: no address, and nothing is refused", got);
});
add("a plain-http address", (check) => {
    const got = outsidePage(HTTP);
    check(only(got, "refused"), "it is refused, and there is no address", got);
    check(/is not an https address/.test(got.refused ?? "") && (got.refused ?? "").includes(JSON.stringify(HTTP)), "it says that this is not an https address, with what was set", got);
    check(SERVED.test(got.refused ?? ""), "it says how the page is to be served", got);
});
add("an https address", (check) => {
    const got = outsidePage("https://outside.example:9911/a/page");
    check(only(got, "address") && got.address === "https://outside.example:9911/a/page", "the address is given, and nothing is refused", got);
    const loose = outsidePage(" HTTPS://Outside.Example ");
    check(loose.address === "https://outside.example/", "the address is as a browser reads it (small letters, its path)", loose);
});
add("not an address", (check) => {
    for (const set of ["outside.example", "//outside.example/"]) {
        const got = outsidePage(set);
        check(only(got, "refused") && /is not an address/.test(got.refused) && got.refused.includes(JSON.stringify(set)), `${JSON.stringify(set)} is refused as not an address, with what was set`, got);
    }
});
add("an address of another kind", (check) => {
    for (const set of ["ws://outside.example/", "file:///outside/page.html", "HTTP://outside.example/"]) {
        const got = outsidePage(set);
        check(only(got, "refused") && /is not an https address/.test(got.refused), `${JSON.stringify(set)} is refused as not an https address`, got);
    }
});

// ------------------------------------------------------------------ II: why the parts are not walked
/** A stand-in for what asks an address: it answers well ("ok"), badly ("bad"), or not at all ("none"); what it was asked is kept. */
const requestThat = (answers) => {
    const asked = [];
    return {
        asked,
        get: async (address) => {
            asked.push(address);
            if (answers === "none") throw new Error("the stand-in does not answer");
            return { ok: () => answers === "ok" };
        },
    };
};
add("not walked: OUTSIDE_PAGE is not set", async (check) => {
    const request = requestThat("ok");
    const why = await outsideLacking(outsidePage(undefined), request);
    check(typeof why === "string" && /is not set/.test(why), "the reason is that it is not set", why);
    check(request.asked.length === 0, "no address is asked", request.asked);
});
add("walked: an https address that answers", async (check) => {
    const request = requestThat("ok");
    const why = await outsideLacking(outsidePage(ADDRESS), request);
    check(why === "", "there is no reason not to walk", why);
    check(JSON.stringify(request.asked) === JSON.stringify([ADDRESS]), "the address is asked once, and nothing else is", request.asked);
});
for (const [answers, name] of [["bad", "an https address that answers badly"], ["none", "an https address that does not answer"]])
    add(`not walked: ${name}`, async (check) => {
        const why = await outsideLacking(outsidePage(ADDRESS), requestThat(answers));
        check(typeof why === "string" && /nothing answers at/.test(why) && why.includes(ADDRESS), "the reason is that nothing answers, with the address", why);
    });
add("not walked: a refused address, handed over all the same", async (check) => {
    const request = requestThat("ok");
    const why = await outsideLacking(outsidePage(HTTP), request);
    check(typeof why === "string" && /is not an https address/.test(why), "the reason is the refusal", why);
    check(request.asked.length === 0, "the refused address is not asked", request.asked);
});

// ------------------------------------------------------------------ III: what a walk asks first, in a process
const driver = path.join(folder, "asks-first.mjs");
fs.writeFileSync(driver, `import { outsidePageOrEnd } from ${JSON.stringify(pathToFileURL(path.join(here, "outside-page.mjs")).href)};\nconst page = outsidePageOrEnd("a-walk.mjs");\nconsole.log(\`WENT ON \${JSON.stringify(page)}\`);\n`);
/** The variables of this process without what a case sets itself. */
const plain = Object.fromEntries(Object.entries(process.env).filter(([name]) => name !== "OUTSIDE_PAGE" && name !== "CHROME" && name !== "SHOTS"));
const run = (argv, env) => spawnSync(process.execPath, argv, { cwd: folder, env: { ...plain, ...env }, encoding: "utf8", timeout: 60_000 });
add("asked first by a walk: OUTSIDE_PAGE is not set", (check) => {
    const ran = run([driver], {});
    check(ran.status === 0 && /^WENT ON \{"unset":".*is not set/.test(ran.stdout), "the process goes on, with no address", { status: ran.status, stdout: ran.stdout, stderr: ran.stderr });
});
add("asked first by a walk: an https address", (check) => {
    const ran = run([driver], { OUTSIDE_PAGE: ADDRESS });
    check(ran.status === 0 && ran.stdout.trim() === `WENT ON ${JSON.stringify({ address: ADDRESS })}`, "the process goes on, with the address", { status: ran.status, stdout: ran.stdout, stderr: ran.stderr });
});
add("asked first by a walk: a plain-http address", (check) => {
    const ran = run([driver], { OUTSIDE_PAGE: HTTP });
    check(ran.status === 2, "the process ends with 2", { status: ran.status, signal: ran.signal });
    check(/^a-walk\.mjs: not started: OUTSIDE_PAGE is not an https address: /.test(ran.stderr) && SERVED.test(ran.stderr) && /Nothing was walked, and no browser was started\.\n$/.test(ran.stderr), "it says the walk's name, why, how the page is to be served, and that nothing was walked", ran.stderr);
    check(!/WENT ON/.test(ran.stdout), "nothing is done after", ran.stdout);
});

// ------------------------------------------------------------------ IV: the two walks themselves
/** A stand-in for the browser's program: it writes down that it was started, and ends. */
const browser = path.join(folder, "browser.sh");
fs.writeFileSync(browser, '#!/bin/sh\necho started >> "$STAND_IN_BROWSER_NOTE"\nexit 1\n', { mode: 0o755 });
for (const walk of ["flows.mjs", "partition.mjs"])
    for (const [set, name, why] of [[HTTP, "a plain-http OUTSIDE_PAGE", "is not an https address"], ["outside.example", "an OUTSIDE_PAGE that is not an address", "is not an address"]])
        add(`${walk}, started with ${name}`, (check, n) => {
            const note = path.join(folder, `browser-started-${n}.txt`);
            // (The port is no chain's: nothing listens there. What the walk would write, it would write in the run folder.)
            const ran = run([path.join(here, walk), "1"], { OUTSIDE_PAGE: set, CHROME: browser, STAND_IN_BROWSER_NOTE: note, SHOTS: path.join(folder, `shots-${n}`) });
            const said = ran.stderr.startsWith(`${walk}: not started: OUTSIDE_PAGE ${why}: ${JSON.stringify(set)}`) && /Nothing was walked, and no browser was started\.\n$/.test(ran.stderr);
            check(ran.status === 2 && said && ran.stdout === "" && !fs.existsSync(note), "the run ends with 2, says its own name and why, and prints nothing else; no browser was started", { status: ran.status, signal: ran.signal, stdout: ran.stdout.slice(0, 300), stderr: ran.stderr.slice(0, 600), browserStarted: fs.existsSync(note) });
        });

// ------------------------------------------------------------------ run
const lines = [];
try {
    for (const [at, one] of cases.entries()) {
        const label = `${at + 1}. ${one.name}`;
        const check = (ok, what, found) => void lines.push(ok ? `ok   ${label}: ${what}` : `FAIL ${label}: ${what}\n        found: ${typeof found === "string" ? found.trim().split("\n").join("\n               ") : JSON.stringify(found)}`);
        // (A case that throws is red, and the next one is run.)
        await Promise.resolve()
            .then(() => one.body(check, at + 1))
            .catch((error) => check(false, "the case ran to its end", String(error?.stack ?? error)));
    }
} finally {
    tidy();
}
for (const line of lines) console.log(line);
const bad = lines.filter((line) => line.startsWith("FAIL ")).length;
console.log(bad ? `\n${bad} RED` : `\nall ok (${cases.length} cases)`);
process.exit(bad ? 1 : 0);
