// AN OPEN TAB LEARNS THAT THE NODE NOW SERVES ANOTHER BUILD OF THIS PAGE
// (src/lib/new-build.ts; gofractally/psibase#2529). The page knows the name
// of its own entry script from its load; the entry document the node serves
// now is asked for (one small request to the page's own host) and the two
// are compared. Each test says the fault it is there to catch.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { entryOf, newBuildWatch } from "../src/lib/new-build.ts";

const page = (entry) =>
    `<!doctype html><html><head><meta charset="UTF-8" />\n<script type="module" crossorigin src="${entry}"></script>\n<link rel="modulepreload" crossorigin href="/assets/vendor-D7.js"></head><body><div id="root"></div></body></html>`;
const OLD = "/assets/index-OLD11111.js";
const NEW = "/assets/index-NEW22222.js";

/** A page loaded as OLD, and a node serving `served` (a function: called; throws: no answer). */
const world = ({ served = page(NEW), visible = true, locked = false, dirty = false, held = false } = {}) => {
    const w = { served, visible, locked, dirty, held, own: OLD, asked: 0, reloads: 0, lines: 0, time: 1_000_000 };
    w.watch = newBuildWatch({
        readOwn: () => w.own,
        fetchDocument: async () => {
            w.asked += 1;
            if (typeof w.served === "function") return w.served();
            return w.served;
        },
        visible: () => w.visible,
        locked: () => w.locked,
        dirty: () => w.dirty,
        held: () => w.held,
        reload: () => (w.reloads += 1),
        onStale: () => (w.lines += 1),
        now: () => w.time,
    });
    return w;
};

test("the entry script named by a document", () => {
    assert.equal(entryOf(page(OLD)), OLD);
    assert.equal(entryOf(`<script src="/x.js" type="module"></script>`), "/x.js");
    assert.equal(entryOf("<html><body>the node is locked</body></html>"), undefined);
    assert.equal(entryOf(`<script src="/classic.js"></script>`), undefined);
});

test("another entry name in the served document, on the sign-in screen: reloaded at once", async () => {
    const w = world({ locked: true });
    // What the page would read of itself NOW must not matter: its identity is from its load.
    // (The fault: comparing against a value read after the fetch, which is always equal.)
    w.own = NEW;
    await w.watch.check();
    assert.equal(w.asked, 1);
    assert.equal(w.reloads, 1);
    assert.equal(w.lines, 0);
});

test("on the admin pages with nothing typed: reloaded at once", async () => {
    const w = world();
    await w.watch.check();
    assert.equal(w.reloads, 1);
});

test("with something typed in a form: the line, and no reload until the next navigation", async () => {
    const w = world({ dirty: true });
    await w.watch.check();
    // (The fault: reloading under somebody's unsaved input.)
    assert.equal(w.reloads, 0);
    assert.equal(w.lines, 1);
    assert.equal(w.watch.stale(), true);
    w.watch.navigated();
    assert.equal(w.reloads, 1);
});

test("while the page has work that a reload would lose (a chain being booted): the line, and no reload even at a navigation", async () => {
    const w = world({ held: true });
    await w.watch.check();
    w.watch.navigated();
    assert.equal(w.reloads, 0);
    assert.equal(w.lines, 1);
    // Even on the sign-in screen (the vault locked meanwhile).
    w.locked = true;
    await w.watch.check();
    assert.equal(w.reloads, 0);
    // When the work is done, the next navigation reloads.
    w.held = false;
    w.locked = false;
    w.watch.navigated();
    assert.equal(w.reloads, 1);
});

test("nothing is asked while the document is hidden", async () => {
    const w = world({ visible: false });
    await w.watch.check();
    w.time += 120_000;
    await w.watch.check();
    // (The fault: a timer that asks whether or not anybody is looking.)
    assert.equal(w.asked, 0);
    w.visible = true;
    await w.watch.check();
    assert.equal(w.asked, 1);
});

test("the same entry name: nothing; and a navigation then does not reload", async () => {
    const w = world({ served: page(OLD) });
    await w.watch.check();
    w.watch.navigated();
    assert.deepEqual([w.asked, w.reloads, w.lines, w.watch.stale()], [1, 0, 0, false]);
});

test("no answer, or an answer that is not the page (a node starting, an error page): nothing, and asked again later", async () => {
    const w = world({ served: () => { throw new TypeError("Failed to fetch"); }, locked: true });
    await w.watch.check();
    w.served = "<html><body>503</body></html>";
    w.time += 10_000;
    await w.watch.check();
    // (The fault: an unreadable document taken for a different build: a reload loop against a node that is down.)
    assert.deepEqual([w.asked, w.reloads], [2, 0]);
    w.served = page(NEW);
    w.time += 10_000;
    await w.watch.check();
    assert.equal(w.reloads, 1);
});

test("many causes at once are one request (focus and visibility arrive together)", async () => {
    const w = world({ served: page(OLD) });
    await Promise.all([w.watch.check(), w.watch.check(), w.watch.check()]);
    await w.watch.check();
    assert.equal(w.asked, 1);
    w.time += 5_000;
    await w.watch.check();
    assert.equal(w.asked, 2);
});

test("once it is known to be stale and the line is up, the node is not asked again; the line is shown once", async () => {
    const w = world({ dirty: true });
    await w.watch.check();
    w.time += 60_000;
    await w.watch.check();
    assert.deepEqual([w.asked, w.lines, w.reloads], [1, 1, 0]);
    // Whoever was typing is done (the form was cleared) and the tab is looked at again: reloaded.
    w.dirty = false;
    w.time += 60_000;
    await w.watch.check();
    assert.equal(w.reloads, 1);
});
