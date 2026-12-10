// What a page knows of the dock (src/dock.ts; gofractally/psibase#2444): when
// it is "in the dock" (the browser's word, never a message's), and the way
// back to the dock for a page the dock sent through the sign-in page.
import assert from "node:assert/strict";
import { test } from "node:test";

const { DOCK_APP, DOCK_RETURN, framedByDock, ownsTab, returnToDock, withDockReturn } = await import("../src/dock.ts");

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
    assert.deepEqual(went, [`${DOCK}/dock/#/@tokens/send?to=bob#memo`]);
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
