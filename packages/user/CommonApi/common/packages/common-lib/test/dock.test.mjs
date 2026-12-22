// What a page knows of the dock (src/dock.ts; gofractally/psibase#2444): when
// it is "in the dock" (the browser's word, never a message's), and the way
// back to the dock for a page the dock sent through the sign-in page.
import assert from "node:assert/strict";
import { test } from "node:test";

const { DOCK_APP, DOCK_RETURN, appAddressInDock, HELD_TURNS, dock, dockOrigin, everyWhileVisible, framedByDock, makeVisibility, networkHost, onlyInHome, ownsTab, returnToDock, withDockReturn } = await import("../src/dock.ts");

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

test("what a person is handed is the app's address in the dock, with what follows # kept; never the app's own origin", () => {
    const forum = { protocol: "https:", host: "forum.net.example:8443" };
    assert.equal(appAddressInDock("/c/cats/join", "s3cret", forum), `${DOCK}/@forum/c/cats/join#s3cret`);
    assert.equal(appAddressInDock("/c/cats/join", "#s3cret", forum), `${DOCK}/@forum/c/cats/join#s3cret`);
    assert.equal(appAddressInDock("/c/cats/t/4/2", "", forum), `${DOCK}/@forum/c/cats/t/4/2`);
    assert.equal(appAddressInDock("c/cats?x=1", "", forum), `${DOCK}/@forum/c/cats?x=1`);
    assert.ok(!appAddressInDock("/c/cats/join", "s3cret", forum).startsWith("https://forum."));
});

test("without the mark nothing happens, and nothing in a frame", () => {
    const plain = at("?to=bob");
    assert.equal(returnToDock(plain.w), false);
    assert.deepEqual(plain.went, []);
    const framed = at(`?${DOCK_RETURN}=1`, false);
    assert.equal(returnToDock(framed.w), false);
    assert.deepEqual(framed.went, []);
});

test("AN APP'S PAGE AT THE TOP OF ITS TAB hands the tab to Home with the same app at the same place, and says it is leaving", () => {
    const deep = at("?to=bob", true, "/send", "#memo");
    assert.equal(onlyInHome(deep.w), true);
    assert.deepEqual(deep.went, [`${DOCK}/@tokens/send?to=bob#memo`]);
    const root = at("", true, "/");
    assert.equal(onlyInHome(root.w), true);
    assert.deepEqual(root.went, [`${DOCK}/@tokens/`]);
    // (The dock's own mark is not carried on: it has done its work.)
    const marked = at(`?${DOCK_RETURN}=1&to=bob`, true, "/send");
    assert.equal(onlyInHome(marked.w), true);
    assert.deepEqual(marked.went, [`${DOCK}/@tokens/send?to=bob`]);
});

test("in a frame the page stays and goes on; so does Home's own page, and a page whose host has no network above it", () => {
    const framed = at("?to=bob", false);
    assert.equal(onlyInHome(framed.w), false);
    assert.deepEqual(framed.went, []);
    const home = at("", true, "/@tokens/send");
    home.w.location.host = `${DOCK_APP}.net.example:8443`;
    assert.equal(onlyInHome(home.w), false);
    assert.deepEqual(home.went, []);
    for (const host of ["localhost:5173", "127.0.0.1:8443"]) {
        const alone = at("", true, "/");
        alone.w.location.host = host;
        assert.equal(onlyInHome(alone.w), false);
        assert.deepEqual(alone.went, []);
    }
});

test("only a page of its own may take the tab somewhere without a press: a framed page never, in the dock or under any other parent", () => {
    const own = {};
    own.top = own;
    assert.equal(ownsTab(own), true);
    assert.equal(ownsTab({ top: {} }), false);
});


// ---------------------------------------------------------------------
// THE PEER INTRODUCER, as a page has it (`dock.peer`, src/dock.ts `peerOf`).
const { peerOf, peerHeard, PeerError, PEER_MAX_BYTES } = await import("../src/dock.ts");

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
    // (The servers of a connection are given to nobody who is not signed in: the dock is not even asked.)
    const visitor = peerPage({ account: null, supervisor: false, carries: ["peer"] });
    await refused(visitor.peer.iceServers(), "signed-out");
    assert.deepEqual(visitor.posted, []);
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

// THE SERVERS A CONNECTION MAY TRY (`iceServers`): the dock's word, asked of the dock each time.
const HOST_GAVE = {
    stun: ["stun:turn.host.example:3478"],
    turn: [{ urls: ["turn:turn.host.example:3478?transport=udp", "turns:turn.host.example:5349?transport=tcp"], username: "1797146262:alice.home", credential: "c2VjcmV0IG9mIHRoZSByZWxheQ==", expires: 1797146262 }],
};

test("peer: the servers are asked of the dock, naming no app and no host, and are handed on as the dock gave them", async () => {
    const { peer, posted, said, settle } = peerPage();
    const asked = peer.iceServers();
    await settle();
    assert.deepEqual(posted, [{ type: "peer", op: "ice-servers", id: 1 }]);
    said({ type: "peer-reply", id: 1, ok: true, value: HOST_GAVE });
    assert.deepEqual(await asked, HOST_GAVE);
    // (Asked again for the next connection: nothing is kept on the page. The dock keeps what holds.)
    const again = peer.iceServers();
    await settle();
    assert.deepEqual(posted[1], { type: "peer", op: "ice-servers", id: 2 });
    said({ type: "peer-reply", id: 2, ok: true, value: { stun: ["stun:own.example:3478"], turn: [] } });
    assert.deepEqual(await again, { stun: ["stun:own.example:3478"], turn: [] });
});

test("peer: where the person's host gave no servers the lists are empty and the dock's reason comes with them, each as its own word", async () => {
    for (const why of ["no-host", "no-relay", "no-relay-secret", "locked", "too-often", "over-allowance", "refused", "unreachable", "unreadable"]) {
        const { peer, said, settle } = peerPage();
        const asked = peer.iceServers();
        await settle();
        said({ type: "peer-reply", id: 1, ok: true, value: { stun: [], turn: [], why } });
        assert.deepEqual(await asked, { stun: [], turn: [], why });
    }
    // (The reason is about the host: what the person configured themselves comes all the same.)
    const { peer, said, settle } = peerPage();
    const asked = peer.iceServers();
    await settle();
    said({ type: "peer-reply", id: 1, ok: true, value: { stun: ["stun:own.example:3478"], turn: [], why: "unreachable" } });
    assert.deepEqual(await asked, { stun: ["stun:own.example:3478"], turn: [], why: "unreachable" });
});

test("peer: an answer that is not a list of servers is refused whole, and nothing of it is handed on", async () => {
    const turn = HOST_GAVE.turn[0];
    const long = "stun:" + "x".repeat(252);
    for (const value of [
        undefined,
        null,
        "stun:turn.host.example:3478",
        [],
        { stun: [] },
        { stun: "stun:turn.host.example:3478", turn: [] },
        { stun: [7], turn: [] },
        { stun: [""], turn: [] },
        { stun: [long], turn: [] },
        { stun: Array.from({ length: 17 }, (_, n) => `stun:s${n}.example:3478`), turn: [] },
        { stun: [], turn: [null] },
        { stun: [], turn: [{ ...turn, urls: 7 }] },
        { stun: [], turn: [{ ...turn, urls: [] }] },
        { stun: [], turn: [{ ...turn, urls: ["turn:a.example:3478", 7] }] },
        { stun: [], turn: [{ ...turn, username: "" }] },
        { stun: [], turn: [{ ...turn, credential: undefined }] },
        { stun: [], turn: [{ ...turn, credential: "c".repeat(257) }] },
        { stun: [], turn: [{ ...turn, expires: "1797146262" }] },
        { stun: [], turn: [{ ...turn, expires: NaN }] },
        { stun: [], turn: Array.from({ length: 17 }, () => turn) },
        { stun: [], turn: [], why: "made-up" },
        { stun: [], turn: [], why: 7 },
    ]) {
        const { peer, said, settle } = peerPage();
        const asked = peer.iceServers();
        await settle();
        said({ type: "peer-reply", id: 1, ok: true, value });
        await refused(asked, "unavailable");
    }
    // (At the bounds it is one: sixteen of each, a text of 256 letters.)
    const most = { stun: Array.from({ length: 16 }, (_, n) => `stun:s${n}.example:3478`), turn: Array.from({ length: 16 }, () => ({ ...turn, urls: "turn:" + "y".repeat(251) })) };
    const { peer, said, settle } = peerPage();
    const asked = peer.iceServers();
    await settle();
    said({ type: "peer-reply", id: 1, ok: true, value: most });
    assert.deepEqual(await asked, most);
});

test("peer: the dock's refusal to hand out servers comes as its code, as for every call", async () => {
    const { peer, said, settle } = peerPage();
    const asked = peer.iceServers();
    await settle();
    said({ type: "peer-reply", id: 1, ok: false, code: "signed-out", message: "nobody is signed in" });
    await refused(asked, "signed-out");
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
