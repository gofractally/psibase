// What a page knows of the dock (src/dock.ts; gofractally/psibase#2444): when
// it is "in the dock" (the browser's word, never a message's), and the way
// back to the dock for a page the dock sent through the sign-in page.
import assert from "node:assert/strict";
import { test } from "node:test";

const { DOCK_APP, DOCK_RETURN, HELD_TURNS, dock, dockOrigin, everyWhileVisible, framedByDock, makeVisibility, networkHost, ownsTab, returnToDock, withDockReturn } = await import("../src/dock.ts");

const DOCK = `https://${DOCK_APP}.net.example:8443`;
const page = (ancestors, framed = true) => {
    const w = { location: { protocol: "https:", host: "tokens.net.example:8443", ancestorOrigins: ancestors } };
    w.parent = framed ? {} : w;
    return w;
};

test("a page of its own is not in the dock", () => {
    assert.equal(framedByDock(page([], false)), false);
});

test("a page is in the dock only when the browser lists the dock, at the top, as its one ancestor", () => {
    assert.equal(framedByDock(page([DOCK])), true);
});

test("under any other parent it is not, whatever that parent says", () => {
    assert.equal(framedByDock(page(["https://evil.example"])), false);
    assert.equal(framedByDock(page(["https://tokens.net.example:8443"])), false);
    // The dock's host on another scheme, port or network is not the dock.
    assert.equal(framedByDock(page([`http://${DOCK_APP}.net.example:8443`])), false);
    assert.equal(framedByDock(page([`https://${DOCK_APP}.net.example`])), false);
    assert.equal(framedByDock(page([`https://${DOCK_APP}.other.example:8443`])), false);
});

test("nor when the dock is not the page's own parent at the top", () => {
    // The dock framed by another site, or another page between the dock and this one.
    assert.equal(framedByDock(page([DOCK, "https://evil.example"])), false);
    assert.equal(framedByDock(page(["https://evil.example", DOCK])), false);
});

test("where the browser lists no ancestors it is not known: the hello decides", () => {
    assert.equal(framedByDock(page(undefined)), undefined);
});

const at = (search, top = true, pathname = "/send", hash = "") => {
    const went = [];
    const w = { location: { protocol: "https:", host: "tokens.net.example:8443", pathname, search, hash, replace: (to) => went.push(to) } };
    w.top = top ? w : {};
    return { w, went };
};

test("an address is marked before its fragment", () => {
    assert.equal(withDockReturn("/"), `/?${DOCK_RETURN}=1`);
    assert.equal(withDockReturn("/send?to=bob#memo"), `/send?to=bob&${DOCK_RETURN}=1#memo`);
});

test("a top-level page with the mark goes to the dock, at this app and path less the mark", () => {
    const { w, went } = at(`?to=bob&${DOCK_RETURN}=1`, true, "/send", "#memo");
    assert.equal(returnToDock(w), true);
    assert.deepEqual(went, [`${DOCK}/@tokens/send?to=bob#memo`]);
});

test("without the mark nothing happens, and nothing in a frame", () => {
    const plain = at("?to=bob");
    assert.equal(returnToDock(plain.w), false);
    assert.deepEqual(plain.went, []);
    const framed = at(`?${DOCK_RETURN}=1`, false);
    assert.equal(returnToDock(framed.w), false);
    assert.deepEqual(framed.went, []);
});

test("only a page of its own may take the tab somewhere without a press: a framed page never, in the dock or under any other parent", () => {
    const own = {};
    own.top = own;
    assert.equal(ownsTab(own), true);
    assert.equal(ownsTab({ top: {} }), false);
});


// ---------------------------------------------------------------------
// SHOWN TO THE PERSON OR NOT (`dock.visible`, `dock.onVisibility`, `dock.every`).

/** A document whose tab can be hidden and shown. */
const tab = (state = "visible") => {
    const listeners = [];
    return {
        visibilityState: state,
        addEventListener: (type, listener) => type === "visibilitychange" && listeners.push(listener),
        turn(to) {
            this.visibilityState = to;
            for (const listener of listeners) listener();
        },
    };
};

test("with no dock the answer is the document's own", () => {
    const doc = tab();
    const page = makeVisibility(doc);
    const heard = [];
    page.on((visible) => heard.push(visible));
    assert.equal(page.visible(), true);
    doc.turn("hidden");
    assert.equal(page.visible(), false);
    doc.turn("visible");
    assert.deepEqual(heard, [false, true]);
});

test("in the dock a page the dock says is in the back is not shown, though its document says visible", () => {
    const doc = tab();
    const page = makeVisibility(doc);
    const heard = [];
    page.on((visible) => heard.push(visible));
    page.dockSaid(false);
    assert.equal(doc.visibilityState, "visible");
    assert.equal(page.visible(), false);
    page.dockSaid(true);
    assert.equal(page.visible(), true);
    assert.deepEqual(heard, [false, true]);
});

test("a page loaded in the back is told so before it hears of any change, and a word said twice is told once", () => {
    const page = makeVisibility(tab());
    page.dockSaid(false); // the hello
    const heard = [];
    page.on((visible) => heard.push(visible));
    assert.equal(page.visible(), false);
    page.dockSaid(false);
    assert.deepEqual(heard, []);
    page.dockSaid(true);
    page.dockSaid(true);
    assert.deepEqual(heard, [true]);
});

test("the dock's word and the document's are one answer: shown only when both say so, and a change that changes nothing is not told", () => {
    const doc = tab();
    const page = makeVisibility(doc);
    const heard = [];
    page.on((visible) => heard.push(visible));
    page.dockSaid(false); // another app in front
    doc.turn("hidden"); // then the tab is hidden: still not shown, nothing told
    doc.turn("visible");
    assert.deepEqual(heard, [false]);
    doc.turn("hidden");
    page.dockSaid(true); // in front of a hidden tab: not shown
    assert.equal(page.visible(), false);
    doc.turn("visible");
    assert.deepEqual(heard, [false, true]);
});

test("a listener that stopped hears no more, and one that throws does not silence the next", () => {
    const page = makeVisibility(tab());
    const heard = [];
    const errors = console.error;
    console.error = () => undefined;
    try {
        page.on(() => {
            throw new Error("mine");
        });
        const stop = page.on((visible) => heard.push(visible));
        page.dockSaid(false);
        stop();
        page.dockSaid(true);
    } finally {
        console.error = errors;
    }
    assert.deepEqual(heard, [false]);
});

/** A clock whose one timer is run by hand. */
const hand = () => {
    const made = { run: undefined, sets: 0, clears: 0 };
    return {
        made,
        set: (run) => ((made.run = run), made.sets++, made.sets),
        clear: (timer) => {
            if (timer !== undefined && timer === made.sets) made.run = undefined;
        },
        tick: () => made.run?.(),
    };
};

test("periodic work runs while the page is shown, keeps no timer while it is not, and runs once at once when it is shown again", () => {
    const page = makeVisibility(tab());
    const clock = hand();
    let runs = 0;
    const stop = everyWhileVisible(page, 1000, () => runs++, clock);
    clock.tick();
    clock.tick();
    assert.equal(runs, 2);
    page.dockSaid(false);
    assert.equal(clock.made.run, undefined, "no timer is kept in the back");
    clock.tick();
    assert.equal(runs, 2);
    page.dockSaid(true);
    assert.equal(runs, 3, "one catch-up as it comes to the front");
    clock.tick();
    assert.equal(runs, 4);
    stop();
    assert.equal(clock.made.run, undefined);
    page.dockSaid(false);
    page.dockSaid(true);
    assert.equal(runs, 4, "nothing after it was stopped");
});

test("work that throws as the page is shown again does not leave the page with no timer: the next tick still runs", () => {
    const page = makeVisibility(tab());
    const clock = hand();
    let runs = 0;
    let faulty = false;
    everyWhileVisible(
        page,
        1000,
        () => {
            runs++;
            if (faulty) throw new Error("the work's own fault");
        },
        clock,
    );
    page.dockSaid(false);
    faulty = true;
    const errors = console.error;
    const said = [];
    console.error = (error) => said.push(String(error?.message ?? error));
    try {
        // (makeVisibility tells each listener apart from the others and logs what one throws.)
        page.dockSaid(true);
    } finally {
        console.error = errors;
    }
    assert.equal(runs, 1, "the catch-up ran, and threw");
    assert.deepEqual(said, ["the work's own fault"], "the fault is not hidden");
    assert.notEqual(clock.made.run, undefined, "the period started again all the same");
    faulty = false;
    clock.tick();
    assert.equal(runs, 2, "the next tick runs");
    // A throw on an ordinary tick is the caller's to see, and the timer stays.
    faulty = true;
    assert.throws(() => clock.tick(), /the work's own fault/);
    faulty = false;
    clock.tick();
    assert.equal(runs, 4);
});

test("one run at a time: a turn that comes while the last promise has not settled is skipped, a tick's and the one on return alike", async () => {
    const page = makeVisibility(tab());
    const clock = hand();
    let started = 0;
    let settle;
    const work = () => {
        started++;
        return new Promise((resolve, reject) => (settle = { resolve, reject }));
    };
    everyWhileVisible(page, 1000, work, clock);
    clock.tick();
    assert.equal(started, 1);
    clock.tick();
    clock.tick();
    assert.equal(started, 1, "ticks while the read is under way start no second read");
    // The page goes to the back and returns while that read is still under way: no second read on return either.
    page.dockSaid(false);
    page.dockSaid(true);
    assert.equal(started, 1);
    assert.notEqual(clock.made.run, undefined, "and the period runs again");
    settle.resolve();
    await new Promise((resolve) => setImmediate(resolve));
    clock.tick();
    assert.equal(started, 2, "once it settled the next tick reads");
    // A read that FAILS frees the next turn too, and its failure is said.
    const errors = console.error;
    const said = [];
    console.error = (error) => said.push(String(error?.message ?? error));
    try {
        settle.reject(new Error("the read failed"));
        await new Promise((resolve) => setImmediate(resolve));
    } finally {
        console.error = errors;
    }
    assert.deepEqual(said, ["the read failed"]);
    clock.tick();
    assert.equal(started, 3);
});

test("a run that NEVER ends is given up after HELD_TURNS skipped turns: the work is run again, and its late end frees nothing of the next", async () => {
    const page = makeVisibility(tab());
    const clock = hand();
    const ends = [];
    const work = () => new Promise((resolve) => ends.push(resolve));
    everyWhileVisible(page, 1000, work, clock);
    const errors = console.error;
    const said = [];
    console.error = (error) => said.push(String(error?.message ?? error));
    try {
        clock.tick();
        assert.equal(ends.length, 1);
        for (let i = 0; i < HELD_TURNS; i++) clock.tick();
        assert.equal(ends.length, 1, "held for HELD_TURNS turns");
        assert.deepEqual(said, []);
        clock.tick();
        assert.equal(ends.length, 2, "then given up: the work runs again");
        assert.equal(said.length, 1);
        assert.match(said[0], /has not ended after 5 periods of 1000 ms/);
        // The run that was given up ends at last: the one under way is still the one held for.
        ends[0]();
        await new Promise((resolve) => setImmediate(resolve));
        clock.tick();
        assert.equal(ends.length, 2, "a late end of the old run does not free the turn of the new one");
        // The new run ends: the next tick reads, and nothing more is said.
        ends[1]();
        await new Promise((resolve) => setImmediate(resolve));
        clock.tick();
        assert.equal(ends.length, 3);
        assert.equal(said.length, 1);
        // And a work that never ends at all still runs once every HELD_TURNS + 1 periods, for good.
        for (let i = 0; i < 2 * (HELD_TURNS + 1); i++) clock.tick();
        assert.equal(ends.length, 5);
    } finally {
        console.error = errors;
    }
});

test("work that returns nothing is never held: every tick runs", () => {
    const page = makeVisibility(tab());
    const clock = hand();
    let runs = 0;
    everyWhileVisible(page, 1000, () => void runs++, clock);
    clock.tick();
    clock.tick();
    clock.tick();
    assert.equal(runs, 3);
});

test("the dock's origin is this host less its first name; a bare name or an address has no network, so no dock", () => {
    assert.equal(networkHost("tokens.net.example:8443"), "net.example:8443");
    assert.equal(networkHost("tokens.psibase.localhost"), "psibase.localhost");
    assert.equal(dockOrigin({ protocol: "https:", host: "tokens.net.example:8443" }), DOCK);
    for (const host of ["localhost", "localhost:8080", "127.0.0.1", "127.0.0.1:8080", "[::1]:8080", "net.", ".example", ""]) {
        assert.equal(networkHost(host), undefined, host);
        assert.equal(dockOrigin({ protocol: "http:", host }), undefined, host);
        // Whatever frames such a page, and whatever it calls itself, is not the dock.
        const w = { location: { protocol: "http:", host, ancestorOrigins: [`http://${DOCK_APP}.${host.slice(host.indexOf(".") + 1)}`] }, parent: {} };
        assert.equal(framedByDock(w), false, host);
    }
});

test("periodic work asked for by a page in the back starts when the page is first shown", () => {
    const page = makeVisibility(tab("hidden"));
    const clock = hand();
    let runs = 0;
    everyWhileVisible(page, 1000, () => runs++, clock);
    assert.equal(clock.made.run, undefined);
    assert.equal(runs, 0);
});

test("where there is no page at all (no window) the helper says shown and keeps time by itself", () => {
    assert.equal(typeof window, "undefined");
    assert.equal(dock.visible(), true);
    const stop = dock.onVisibility(() => assert.fail("never told"));
    stop();
});
