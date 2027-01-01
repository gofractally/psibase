// THE FAULTS tables.test.mts IS HELD AGAINST. Each is ONE change of a source of the store of the plugins' tables,
// made in the text the test SERVES to the browser (its TABLES_FAULT) and never in the tree's files: nothing is
// written and nothing is built. With a fault planted, the test must fail in the sub-tests named here, each at its
// assertion, and pass every other.
//
//   node tables-faults.mjs list
//   PLAYWRIGHT_CORE=<as for the test> [WALK_BROWSER=webkit] node tables-faults.mjs run <fault> [<fault> ...]
//   PLAYWRIGHT_CORE=<as for the test> [WALK_BROWSER=webkit] node tables-faults.mjs run all
//
// `run` runs the test once for each fault, in ONE engine (Chromium unless WALK_BROWSER says WebKit), and judges each
// run: `held` only if exactly the fault's sub-tests failed, every one of them by an assertion (not by a throw before
// it, and not by running out of time), and all others passed. It exits 0 only if every fault named was held.
import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));

// The test's sub-tests, in its order.
const LOADED = "the page loaded what the store is made of";
const REFUSED = "a batch whose check fails writes nothing";
const LATE_ABORT = "a batch aborted late writes nothing in either table";
const THROWN = "a write that throws takes the earlier writes of its batch with it";
const BEFORE = "checks see the rows as they were before the batch, also for a key named twice";
const CONNECTIONS = "two connections of one page, no lock between them: a check and its write are one transaction";
const TABS = "two tabs racing a check-then-write: exactly one wins";
const BOUNDED = "a 50-row page reads at most 51 values even deep in 50,000 rows";
const ORDER = "both directions match pageOf, with gaps, bounds, the empty key and the neighbouring tables";
const BYTES = "a page ends before the row that would pass 32 MiB of values and says that rows lie beyond it, by either way of reading; rows of exactly 32 MiB together are one page";
const OWN_BYTES = "a stored row holds its own bytes only, key and value";
const ONE_TURN = "a read, a write and a read issued in one turn: the second read sees the write";
const LOCKED = "two checked writes of one app asked of the store in one turn, on a table an adapter keeps, do not cross: one is applied, the other sees its result and is refused by its check, and no write is lost";
const COMBINED = "point reads issued in one turn are combined and give each its own row";
const UPGRADE = "a database of version 1 is emptied by the step to version 2, and what is written after is kept";
const ALL = [LOADED, REFUSED, LATE_ABORT, THROWN, BEFORE, CONNECTIONS, TABS, BOUNDED, ORDER, BYTES, OWN_BYTES, ONE_TURN, LOCKED, COMBINED, UPGRADE];

const FAULTS = {
    "no-reads-module": {
        what: "the source tables.ts imports its grouped reads from is not served",
        plant: { file: "idb-table-reads", omit: true },
        fails: [LOADED],
        // (The test goes no further without the store.)
        runs: [LOADED],
    },
    "writes-without-match": {
        what: "a batch's writes are made when its checks have been read, whether they held or not",
        plant: { file: "tables", from: "if (--unchecked === 0 && matches) write();", to: "if (--unchecked === 0) write();" },
        fails: [REFUSED, BEFORE, CONNECTIONS, TABS],
    },
    "write-per-transaction": {
        what: "each write of a batch is put in a transaction of its own",
        plant: { file: "tables", from: "else store.put(exact(w.value), key(w));", to: 'else database.transaction(ROWS, "readwrite").objectStore(ROWS).put(exact(w.value), key(w));' },
        fails: [LATE_ABORT, THROWN, BEFORE, CONNECTIONS],
    },
    "no-abort-on-throw": {
        what: "a write that throws does not abort its batch's transaction",
        plant: { file: "tables", from: "tx.abort();", to: "void 0;" },
        fails: [THROWN],
    },
    "writes-at-first-check": {
        what: "a batch's writes are made from the first check that holds, before the others are read",
        plant: { file: "tables", from: "if (--unchecked === 0 && matches) write();", to: "if (matches) write();" },
        fails: [BEFORE, CONNECTIONS],
    },
    "check-in-its-own-transaction": {
        what: "a batch's check is read in a transaction of its own, not in the one that writes",
        plant: { file: "tables", from: "const request = store.get(key(w));", to: 'const request = database.transaction(ROWS, "readonly").objectStore(ROWS).get(key(w));' },
        fails: [REFUSED, THROWN, BEFORE, CONNECTIONS, TABS],
    },
    "window-without-count": {
        what: "the one-request window of a page is asked for with no count",
        plant: { file: "tables", from: "count: size + 1, direction })", to: "direction })" },
        fails: [BOUNDED],
        // (Only an engine that has the one-request window shows it.)
        engines: ["chromium"],
    },
    "cursor-not-stopped": {
        what: "the cursor of a page goes on after the row that says there are more",
        plant: { file: "tables", from: "if (!more) row.continue();", to: "row.continue();" },
        fails: [BOUNDED],
    },
    "lower-bound-inclusive": {
        what: "a page's `after` is taken as the first row of the page",
        plant: { file: "tables", from: "IDBKeyRange.bound(start, end, !!lower, !!upper)", to: "IDBKeyRange.bound(start, end, false, !!upper)" },
        fails: [BOUNDED, ORDER, BYTES],
    },
    "range-before-no-bytes": {
        what: "a page before the key of no bytes asks IndexedDB for a range, which has equal bounds and an open end",
        plant: { file: "tables", from: "const bounds = upper?.length === 0 ? undefined : IDBKeyRange.bound(start, end, !!lower, !!upper);", to: "const bounds = IDBKeyRange.bound(start, end, !!lower, !!upper);" },
        fails: [ORDER],
    },
    "bound-of-no-bytes-is-none": {
        what: "a page's bound of no bytes is taken as no bound",
        plant: { file: "tables", from: "if (c == null) return undefined;", to: "if (c == null || c.length === 0) return undefined;" },
        fails: [ORDER],
    },
    "ends-of-no-rows-are-no-bytes": {
        what: "the first end of a page of no rows is a key of no bytes",
        plant: { file: "tables", from: "startCursor: edges[0]?.cursor ?? null,", to: "startCursor: edges[0]?.cursor ?? new Uint8Array(0)," },
        fails: [ORDER],
    },
    "page-not-ended-by-its-bytes": {
        what: "a page read from IndexedDB ends by its size alone",
        plant: { file: "tables", from: "if (edges.length === size || endsBefore(edges.length, bytes, node.length, MAX_PAGE_BYTES)) {", to: "if (edges.length === size) {" },
        fails: [BYTES],
    },
    "page-ends-at-the-most": {
        what: "a page ends before the row that brings its values to exactly the most",
        plant: { file: "tables", from: "rows > 0 && bytes + next > most;", to: "rows > 0 && bytes + next >= most;" },
        fails: [BYTES],
    },
    "copy-is-no-copy": {
        what: "a key or a row that is a slice of a larger buffer is stored as that slice",
        plant: { file: "tables", from: "return new Uint8Array(a);", to: "return a;" },
        fails: [OWN_BYTES],
    },
    "write-keeps-the-read-group": {
        what: "a write does not close the group of reads before it: a read after it joins their transaction",
        plant: { file: "tables", from: "pending = undefined;\n        const writes", to: "const writes" },
        fails: [ONE_TURN],
    },
    "write-without-the-lock": {
        what: "the store makes a write at once, where it is called, and does not hand it to the lock",
        plant: { file: "tables", from: "return lock(", to: "return ((_name, run) => run())(" },
        fails: [LOCKED],
    },
    "run-not-split": {
        what: "the combined read takes the values of one unbroken run, also across a key nobody asked for",
        plant: { file: "idb-table-reads", from: "if (!run || run.offset + run.targets.length !== i) {", to: "if (!run) {" },
        fails: [COMBINED],
    },
    "never-combined": {
        what: "reads are never combined",
        plant: { file: "idb-table-reads", from: "const MIN_WINDOWS = 4;", to: "const MIN_WINDOWS = 1000;" },
        fails: [COMBINED],
    },
    "upgrade-without-clear": {
        what: "the step to version 2 does not empty the store",
        plant: { file: "storage-keys", from: "else if (from < 2) open.transaction!.objectStore(ROWS).clear();", to: "else if (from < 2) open.transaction!.objectStore(ROWS);" },
        fails: [UPGRADE],
    },
    "version-not-raised": {
        what: "the store asks for version 1, so there is no step",
        plant: { file: "storage-keys", from: "export const HOST_TABLES_VERSION = 2;", to: "export const HOST_TABLES_VERSION = 1;" },
        fails: [UPGRADE],
    },
};

/** The engine's sub-tests in a run's TAP: each one's name, whether it passed, and for a failed one how it failed. */
const subtests = (tap) => {
    const lines = tap.split("\n");
    const found = [];
    for (let i = 0; i < lines.length; ++i) {
        const m = /^ {4}(ok|not ok) \d+ - (.*)$/.exec(lines[i]);
        if (!m) continue;
        const block = [];
        for (let j = i + 1; j < lines.length && !/^ {6}\.\.\.\s*$/.test(lines[j]) && !/^ {0,4}(ok|not ok|#) /.test(lines[j]); ++j) block.push(lines[j]);
        const stack = block.slice(block.findIndex((line) => /^\s*stack:/.test(line)) + 1).join("\n");
        found.push({
            name: m[2].replace(/ # .*$/, ""),
            ok: m[1] === "ok",
            asserted: block.some((line) => /code: '?ERR_ASSERTION'?/.test(line)),
            line: /tables\.test\.mts:(\d+):\d+/.exec(stack)?.[1],
        });
    }
    return found;
};

const [cmd, ...names] = process.argv.slice(2);
const engine = process.env.WALK_BROWSER ?? "chromium";
if (cmd === "list") {
    for (const [id, f] of Object.entries(FAULTS))
        console.log(`${id}: ${f.what} (${f.plant.file}.ts)${f.engines ? `; ${f.engines.join(", ")} only` : ""}; the test fails in: ${f.fails.map((n) => JSON.stringify(n)).join(", ")}`);
} else if (cmd === "run" && names.length && (names[0] === "all" || names.every((name) => name in FAULTS))) {
    let held = 0;
    const chosen = names[0] === "all" ? Object.keys(FAULTS).filter((id) => !FAULTS[id].engines || FAULTS[id].engines.includes(engine)) : names;
    for (const id of chosen) {
        const fault = FAULTS[id];
        if (fault.engines && !fault.engines.includes(engine)) {
            console.log(`NOT RUN: ${id} is shown by ${fault.engines.join(", ")} only, and this is ${engine}`);
            continue;
        }
        const run = spawnSync(process.execPath, ["--test", "--test-reporter=tap", path.join(here, "tables.test.mts")], {
            encoding: "utf8",
            env: { ...process.env, WALK_BROWSER: engine, TABLES_FAULT: JSON.stringify(fault.plant) },
            maxBuffer: 256 << 20,
        });
        const seen = subtests(run.stdout);
        const failed = seen.filter((s) => !s.ok);
        const passed = seen.filter((s) => s.ok).map((s) => s.name);
        const same = (a, b) => a.length === b.length && a.every((n, i) => n === b[i]);
        const others = (fault.runs ?? ALL).filter((n) => !fault.fails.includes(n));
        const right = same(failed.map((s) => s.name), fault.fails) && failed.every((s) => s.asserted) && same(passed, others);
        console.log(
            `${right ? "held" : "NOT HELD"}: ${id} (${engine}): failed ${failed.map((s) => `${JSON.stringify(s.name)} ${s.asserted ? `at its assertion, line ${s.line}` : "NOT BY AN ASSERTION"}`).join("; ") || "nowhere"}; passed ${passed.length} of the other ${others.length}`,
        );
        if (right) ++held;
        else process.stdout.write(`${run.stdout}${run.stderr}`);
    }
    console.log(`${held} of ${chosen.length} held (${engine})`);
    process.exit(held === chosen.length ? 0 : 1);
} else {
    console.error("usage: see the top of this file");
    process.exit(2);
}
