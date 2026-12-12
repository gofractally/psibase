// What a page knows of the dock (src/dock.ts; gofractally/psibase#2444): when
// it is "in the dock" (the browser's word, never a message's), and the way
// back to the dock for a page the dock sent through the sign-in page.
import assert from "node:assert/strict";
import { test } from "node:test";

const { DOCK_APP, DOCK_RETURN, dock, everyWhileVisible, framedByDock, makeVisibility, ownsTab, returnToDock, withDockReturn } = await import("../src/dock.ts");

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
