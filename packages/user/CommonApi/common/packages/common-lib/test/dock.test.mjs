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
// THE PEER INTRODUCER, as a page has it (`dock.peer`, src/dock.ts `peerOf`).
const { peerOf, peerHeard, PeerError, PEER_MAX_BYTES, ICE_SERVERS_LIVE, ICE_SERVERS_PATH } = await import("../src/dock.ts");

const inDock = { account: "alice", supervisor: true, carries: ["seal", "peer"] };
/** A page's introducer over a made-up dock: what it posted, and the dock's answers fed back. */
const peerPage = (hello = inDock) => {
    const posted = [];
    const state = { waiting: new Map(), nextId: 1, handlers: new Set() };
    const peer = peerOf({ hello: async () => hello, post: (m) => posted.push(m), state: () => state });
    return { peer, posted, state, said: (m) => peerHeard(state, m), settle: () => new Promise((r) => setTimeout(r, 0)) };
};
const refused = async (promise, code) => {
    await assert.rejects(promise, (e) => e instanceof PeerError && e.code === code);
};

test("peer: a page that is not in the dock has no introducer: every call says so, and nothing is posted", async () => {
    const { peer, posted } = peerPage(null);
    await refused(peer.present(), "not-in-dock");
    await refused(peer.send("bob", new Uint8Array(1)), "not-in-dock");
    await refused(peer.isPresent("bob"), "not-in-dock");
    await refused(peer.iceServers(), "not-in-dock");
    assert.deepEqual(posted, []);
});

test("peer: under a dock that does not carry it, or with nobody signed in, it is refused in words", async () => {
    await refused(peerPage({ account: "alice", supervisor: true, carries: ["seal"] }).peer.present(), "unavailable");
    await refused(peerPage({ account: "alice", supervisor: true }).peer.present(), "unavailable");
    await refused(peerPage({ account: null, supervisor: false, carries: ["peer"] }).peer.present(), "signed-out");
});

test("peer: present is asked of the dock once, and names no app", async () => {
    const { peer, posted, said, settle } = peerPage();
    const one = peer.present();
    const two = peer.present();
    await settle();
    assert.deepEqual(posted, [{ type: "peer", op: "present", id: 1 }]);
    said({ type: "peer-reply", id: 1, ok: true });
    await one;
    await two;
    peer.absent();
    assert.deepEqual(posted[1], { type: "peer", op: "absent" });
});

test("peer: send makes the page present first, then hands the dock the account and a copy of the bytes: never an app", async () => {
    const { peer, posted, said, settle } = peerPage();
    const bytes = new Uint8Array([1, 2, 3]);
    const sent = peer.send("bob", bytes);
    await settle();
    said({ type: "peer-reply", id: 1, ok: true });
    await settle();
    bytes[0] = 9;
    assert.deepEqual(posted[1], { type: "peer", op: "send", id: 2, account: "bob", data: new Uint8Array([1, 2, 3]) });
    assert.deepEqual(Object.keys(posted[1]).sort(), ["account", "data", "id", "op", "type"]);
    said({ type: "peer-reply", id: 2, ok: true });
    await sent;
});

test("peer: what is not an account's name, not bytes, or too large is refused here", async () => {
    const { peer, posted } = peerPage();
    await refused(peer.send("Not A Name", new Uint8Array(1)), "bad-arguments");
    await refused(peer.send("bob", "text"), "bad-arguments");
    await refused(peer.send("bob", new Uint8Array(PEER_MAX_BYTES + 1)), "too-large");
    await refused(peer.isPresent("bob@chat"), "bad-arguments");
    assert.deepEqual(posted, []);
});

test("peer: the dock's refusal comes as its code; an unknown one as unavailable", async () => {
    const { peer, said, settle } = peerPage();
    const first = peer.present();
    await settle();
    said({ type: "peer-reply", id: 1, ok: false, code: "rate", message: "slow down" });
    await refused(first, "rate");
    // (Not remembered as present: the next call asks again.)
    const second = peer.present();
    await settle();
    said({ type: "peer-reply", id: 2, ok: false, code: "made-up" });
    await refused(second, "unavailable");
});

test("peer: isPresent is true only for the dock's own yes", async () => {
    const { peer, said, settle } = peerPage();
    const yes = peer.isPresent("bob");
    await settle();
    said({ type: "peer-reply", id: 1, ok: true, value: true });
    assert.equal(await yes, true);
    const no = peer.isPresent("bob");
    await settle();
    said({ type: "peer-reply", id: 2, ok: true, value: "true" });
    assert.equal(await no, false);
});

test("peer: a blob is heard with the sender the dock named, until the handler is taken away; what is not a blob is dropped", () => {
    const { peer, said } = peerPage();
    const got = [];
    const stop = peer.onMessage((m) => got.push(m));
    const I = "00000000000000b1";
    said({ type: "peer-message", from: "bob", instance: I, data: new Uint8Array([7]) });
    said({ type: "peer-message", from: "bob", instance: I, data: "text" });
    said({ type: "peer-message", from: 7, instance: I, data: new Uint8Array([7]) });
    // (Without the node's word for the instance it is not a delivery of this dock's.)
    said({ type: "peer-message", from: "bob", data: new Uint8Array([7]) });
    said({ type: "peer-message", from: "bob", instance: "phone", data: new Uint8Array([7]) });
    stop();
    said({ type: "peer-message", from: "bob", instance: I, data: new Uint8Array([8]) });
    assert.deepEqual(got, [{ from: "bob", instance: I, data: new Uint8Array([7]) }]);
});

test("peer: the schema's refusals and the calls' come as their own codes", async () => {
    for (const code of ["bad-envelope", "unknown-type", "no-schema", "unsolicited-reply", "no-instance"]) {
        const { peer, said, settle } = peerPage();
        const sent = peer.send("bob", new Uint8Array(1));
        await settle();
        said({ type: "peer-reply", id: 1, ok: true });
        await settle();
        said({ type: "peer-reply", id: 2, ok: false, code, message: "no" });
        await refused(sent, code);
    }
});

test("peer: a blob may name the instance it is for, and never the page's own; the page's own is the dock's word", async () => {
    const { peer, posted, said, settle } = peerPage();
    await refused(peer.send("bob", new Uint8Array(1), "laptop"), "bad-arguments");
    const mine = peer.instance();
    await settle();
    said({ type: "peer-reply", id: 1, ok: true, value: "00000000000000a1" });
    assert.equal(await mine, "00000000000000a1");
    // (The dock connected again: another id.)
    said({ type: "peer-instance", instance: "00000000000000a2" });
    assert.equal(await peer.instance(), "00000000000000a2");
    const sent = peer.send("bob", new Uint8Array([1]), "00000000000000b1");
    await settle();
    assert.deepEqual(posted[1], { type: "peer", op: "send", id: 2, account: "bob", data: new Uint8Array([1]), instance: "00000000000000b1" });
    said({ type: "peer-reply", id: 2, ok: true });
    await sent;
});

test("peer: a call hears every reply, each with who sent it, and is over when the dock says so or the page closes it", async () => {
    const { peer, posted, said, settle } = peerPage();
    const heard = [];
    const got = [];
    peer.onMessage((m) => got.push(m));
    const call = peer.call("bob", new Uint8Array([5]), { onReply: (r) => heard.push(r.instance) });
    await settle();
    said({ type: "peer-reply", id: 1, ok: true });
    await settle();
    assert.deepEqual(posted[1], { type: "peer", op: "call", id: 2, account: "bob", data: new Uint8Array([5]) });
    said({ type: "peer-call-reply", id: 2, from: "bob", instance: "00000000000000b1", data: new Uint8Array([1]) });
    said({ type: "peer-call-reply", id: 2, from: "bob", instance: "00000000000000b2", data: new Uint8Array([2]) });
    // (A reply to another call, or to none, is nobody's.)
    said({ type: "peer-call-reply", id: 9, from: "bob", instance: "00000000000000b3", data: new Uint8Array([3]) });
    assert.deepEqual(heard, ["00000000000000b1", "00000000000000b2"]);
    call.close();
    assert.deepEqual(posted[2], { type: "peer", op: "call-close", id: 3, account: "bob", call: 2 });
    said({ type: "peer-reply", id: 2, ok: true, value: 2 });
    assert.deepEqual(await call.replies, [
        { from: "bob", instance: "00000000000000b1", data: new Uint8Array([1]) },
        { from: "bob", instance: "00000000000000b2", data: new Uint8Array([2]) },
    ]);
    // (They went to the call and not to the page's messages.)
    assert.deepEqual(got, []);
    // No reply at all is not an error; a refusal is.
    const none = peer.call("bob", new Uint8Array([5]));
    await settle();
    said({ type: "peer-reply", id: 4, ok: true, value: 0 });
    assert.deepEqual(await none.replies, []);
    const bad = peer.call("bob", new Uint8Array([5]));
    await settle();
    said({ type: "peer-reply", id: 5, ok: false, code: "bad-arguments", message: "not a call's request" });
    await refused(bad.replies, "bad-arguments");
});

test("peer: the ICE servers are empty lists today, and no node is asked (one constant says where it will be)", async () => {
    assert.equal(ICE_SERVERS_LIVE, false);
    assert.equal(ICE_SERVERS_PATH, "/common/ice-servers");
    assert.deepEqual(await peerPage().peer.iceServers(), { stun: [], turn: [] });
});
