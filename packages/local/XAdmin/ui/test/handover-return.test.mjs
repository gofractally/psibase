// Taking the producer's account by a visit to the sign-in page and back:
// the request this page makes, and what it takes of a return.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import { createECDH, generateKeyPairSync } from "node:crypto";
import test from "node:test";

import { NOT_ASKED_HERE, REQUEST_LASTS_MS, SAME_KEY_TWICE, forgetHandover, forgetKeys, forgetOld, forgetRequest, homeAs, keysTakenBefore, mayFinish, requestKeys, signOutForgetting, takeReturn, takeReturnOnLoad } from "../src/lib/handover-return.ts";

const der = (curve) => generateKeyPairSync("ec", { namedCurve: curve }).publicKey.export({ type: "spki", format: "der" });
const hex = (bytes) => Buffer.from(bytes).toString("hex");
/** A secp256k1 public key as the network's Vault gives one: DER, with its point compressed. */
const k1 = () => {
    const pair = createECDH("secp256k1");
    pair.generateKeys();
    return Buffer.concat([Buffer.from("3036301006072a8648ce3d020106052b8104000a032200", "hex"), pair.getPublicKey(null, "compressed")]);
};
const OWNER = k1();
const ACTIVE = k1();
/** (Whether a proof holds is the node's to say: here it is 64 bytes in lowercase hex.) */
const PROOF = { owner: "1a".repeat(64), active: "2b".repeat(64) };
const blockFor = (account) => JSON.stringify({ account, owner: { key: hex(OWNER), seq: "0" }, active: { key: hex(ACTIVE), seq: "0" }, proof: PROOF });

const tab = () => {
    const held = new Map();
    return { held, getItem: (k) => held.get(k) ?? null, setItem: (k, v) => void held.set(k, v), removeItem: (k) => void held.delete(k) };
};
let n = 0;
const random = (bytes) => bytes.fill(++n);
const takeReturnOnLoadOf = (store, hash, now, replaced) => takeReturnOnLoad({ store, now, location: { hash, pathname: "/", search: "" }, history: { replaceState: (...args) => replaced.push(args) } });
const ask = (store, account = "prod", now = 1_000_000) =>
    new URL(requestKeys({ store, random, now, account, signIn: "https://supervisor.net.example:8090", own: "https://x-admin.net.example:8090" }));
const back = (keys, state) => `#${new URLSearchParams({ keys, state })}`;

test("the request: the sign-in page's address with the account, this page's own address to return to, and a value of 32 random bytes", () => {
    const store = tab();
    const to = ask(store);
    assert.equal(`${to.origin}${to.pathname}`, "https://supervisor.net.example:8090/sign-in.html");
    assert.equal(to.searchParams.get("handover"), "prod");
    assert.equal(to.searchParams.get("return"), "https://x-admin.net.example:8090/");
    const state = to.searchParams.get("state");
    // (32 bytes in base64url: 43 characters of the URL-safe alphabet.)
    assert.match(state, /^[A-Za-z0-9_-]{43}$/);
    assert.notEqual(ask(tab()).searchParams.get("state"), state, "two requests carry the same value");
});

test("a return with the value this tab made, for the account it asked for, gives the keys", () => {
    const store = tab();
    const state = ask(store).searchParams.get("state");
    const got = takeReturn({ store, now: 1_000_500, fragment: back(blockFor("prod"), state) });
    assert.equal(got.is, "keys");
    assert.equal(got.text, blockFor("prod"));
    assert.deepEqual(Buffer.from(got.block.owner.key), OWNER);
    assert.deepEqual(Buffer.from(got.block.active.key), ACTIVE);
});

// FAULT: a link somebody else wrote (a page, a message) taken as this page's own: its keys shown for the admin
// to hand the producer's account to.
test("a return with another value, or with none, is refused in words and nothing of it is given", () => {
    const store = tab();
    ask(store);
    for (const fragment of [back(blockFor("prod"), "A".repeat(43)), `#keys=${encodeURIComponent(blockFor("prod"))}`, back(blockFor("prod"), "")]) {
        const got = takeReturn({ store, now: 1_000_500, fragment });
        assert.deepEqual(got, { is: "refused", words: NOT_ASKED_HERE }, fragment);
    }
    // And with no request made in this tab at all.
    assert.deepEqual(takeReturn({ store: tab(), now: 1, fragment: back(blockFor("prod"), "A".repeat(43)) }), { is: "refused", words: NOT_ASKED_HERE });
});

// FAULT: a link from elsewhere using up the request, so that the person's own return is then refused.
test("a return with another value leaves this tab's own request as it was", () => {
    const store = tab();
    const state = ask(store).searchParams.get("state");
    takeReturn({ store, now: 1_000_100, fragment: back(blockFor("prod"), "B".repeat(43)) });
    assert.equal(takeReturn({ store, now: 1_000_200, fragment: back(blockFor("prod"), state) }).is, "keys");
});

// FAULT: the same return taken twice (the link kept, pressed again later, or replayed by whoever saw it).
test("a return is taken once: the same link a second time is refused", () => {
    const store = tab();
    const state = ask(store).searchParams.get("state");
    const fragment = back(blockFor("prod"), state);
    assert.equal(takeReturn({ store, now: 1_000_500, fragment }).is, "keys");
    assert.deepEqual(takeReturn({ store, now: 1_000_600, fragment }), { is: "refused", words: NOT_ASKED_HERE });
    assert.equal(store.held.has("x-admin.handover-request"), false, "the request is still kept");
});

// FAULT: keys for another account than the one this page asked for, handed to the producer's account.
test("a return whose keys are for another account than was asked for is refused, and the request is used up", () => {
    const store = tab();
    const state = ask(store, "prod").searchParams.get("state");
    assert.deepEqual(takeReturn({ store, now: 1_000_500, fragment: back(blockFor("mallory"), state) }), { is: "refused", words: NOT_ASKED_HERE });
    assert.deepEqual(takeReturn({ store, now: 1_000_600, fragment: back(blockFor("prod"), state) }), { is: "refused", words: NOT_ASKED_HERE });
});

// FAULT: a request left open for good: a return taken hours after the person asked.
test("a return later than ten minutes after the request is refused", () => {
    const store = tab();
    const state = ask(store, "prod", 5_000_000).searchParams.get("state");
    assert.equal(takeReturn({ store, now: 5_000_000 + REQUEST_LASTS_MS, fragment: back(blockFor("prod"), state) }).is, "keys");
    const late = tab();
    const state2 = ask(late, "prod", 5_000_000).searchParams.get("state");
    assert.deepEqual(takeReturn({ store: late, now: 5_000_000 + REQUEST_LASTS_MS + 1, fragment: back(blockFor("prod"), state2) }), { is: "refused", words: NOT_ASKED_HERE });
});

// FAULT: the value compared loosely (a prefix, or without regard to case).
test("the value is matched exactly", () => {
    for (const change of [(s) => s.slice(0, -1), (s) => s + "A", (s) => (s === s.toLowerCase() ? s.toUpperCase() : s.toLowerCase())]) {
        const store = tab();
        const state = ask(store).searchParams.get("state");
        assert.equal(takeReturn({ store, now: 1_000_500, fragment: back(blockFor("prod"), change(state)) }).is, "refused");
    }
});

test("the page's own places, and no fragment, are not returns", () => {
    const store = tab();
    ask(store);
    for (const fragment of ["", "#", "#/configuration", "#/setup/create"]) assert.deepEqual(takeReturn({ store, now: 1_000_500, fragment }), { is: "nothing" });
    assert.equal(store.held.size, 1, "a place of the page used the request up");
});

// FAULT: the keys and the value left in the address: in the history, in a reload (which would take the return
// again or show its refusal again), in a copied link.
test("as the page is loaded a return is taken out of the address, taken or refused; the page's own place is left alone", async () => {
    const { takeReturnOnLoad } = await import("../src/lib/handover-return.ts");
    const loaded = (store, hash) => {
        const replaced = [];
        const got = takeReturnOnLoad({ store, now: 1_000_500, location: { hash, pathname: "/", search: "" }, history: { replaceState: (...args) => replaced.push(args) } });
        return { got, replaced };
    };
    const store = tab();
    const state = ask(store).searchParams.get("state");
    const taken = loaded(store, back(blockFor("prod"), state));
    assert.equal(taken.got.is, "keys");
    assert.deepEqual(taken.replaced, [[null, "", "/#/handover"]]);
    const refused = loaded(tab(), back(blockFor("prod"), "C".repeat(43)));
    assert.equal(refused.got.is, "refused");
    assert.deepEqual(refused.replaced, [[null, "", "/#/handover"]]);
    const own = loaded(tab(), "#/peers");
    assert.equal(own.got.is, "nothing");
    assert.deepEqual(own.replaced, []);
});

// NOBODY COMPARES SHORT IDS BEFORE THESE KEYS ARE SET (the page finishes by itself): what a return carries is read
// strictly, and anything but the one shape is refused, the request used up.
// FAULTS: keys of another kind, one key given twice, members nobody asked for, text that is nearly the block.
test("the keys of a return are read strictly: exactly the block, two first keys of the one kind a hand-over takes, each with a proof, for the account asked for", () => {
    const OTHER = der("secp384r1");
    const block = (change) => JSON.stringify({ account: "prod", owner: { key: hex(OWNER), seq: "0" }, active: { key: hex(ACTIVE), seq: "0" }, proof: PROOF, ...change });
    const bad = {
        "a key of a curve the chain does not verify": block({ owner: { key: hex(OTHER), seq: "0" } }),
        "a key of the chain's other curve": block({ owner: { key: hex(der("prime256v1")), seq: "0" } }),
        "a key whose point is not compressed": block({ owner: { key: hex(der("secp256k1")), seq: "0" } }),
        "a key that is not its passkey's first": block({ owner: { key: hex(OWNER), seq: "1" } }),
        "no proof": JSON.stringify({ account: "prod", owner: { key: hex(OWNER), seq: "0" }, active: { key: hex(ACTIVE), seq: "0" } }),
        "a proof for one key only": block({ proof: { owner: PROOF.owner } }),
        "a proof with a member nobody asked for": block({ proof: { ...PROOF, also: "x" } }),
        "a proof one byte short": block({ proof: { ...PROOF, owner: PROOF.owner.slice(2) } }),
        "a proof one byte long": block({ proof: { ...PROOF, active: PROOF.active + "00" } }),
        "a proof in capitals": block({ proof: { ...PROOF, owner: PROOF.owner.toUpperCase() } }),
        "a member nobody asked for": block({ also: 1 }),
        "a key with a member nobody asked for": block({ owner: { key: hex(OWNER), seq: "0", note: "x" } }),
        "a key that is not DER": block({ owner: { key: hex(OWNER).slice(0, -2), seq: "0" } }),
        "a key in capitals": block({ owner: { key: hex(OWNER).toUpperCase(), seq: "0" } }),
        "a number that is not digits": block({ owner: { key: hex(OWNER), seq: "0x0" } }),
        "no owner": JSON.stringify({ account: "prod", active: { key: hex(ACTIVE), seq: "0" }, proof: PROOF }),
        "a list": JSON.stringify([blockFor("prod")]),
        "text that is not JSON": "{account:prod}",
        "nothing": "",
    };
    for (const [what, keys] of Object.entries(bad)) {
        const store = tab();
        const state = ask(store).searchParams.get("state");
        assert.deepEqual(takeReturn({ store, now: 1_000_500, fragment: back(keys, state) }), { is: "refused", words: NOT_ASKED_HERE }, what);
        // (Used up: the true block after it is refused too.)
        assert.equal(takeReturn({ store, now: 1_000_600, fragment: back(blockFor("prod"), state) }).is, "refused", what);
    }
    // ONE KEY GIVEN TWICE, in answer to this tab's own request: refused, used up, and told what happened.
    // (The fault: "This link did not come from a request made on this page", which is not true of it.)
    const twice = block({ active: { key: hex(OWNER), seq: "0" } });
    const store = tab();
    const state = ask(store).searchParams.get("state");
    assert.equal(SAME_KEY_TWICE, "The passkey returned the same key twice, so nothing was handed over.");
    assert.deepEqual(takeReturn({ store, now: 1_000_500, fragment: back(twice, state) }), { is: "refused", words: SAME_KEY_TWICE });
    assert.equal(takeReturn({ store, now: 1_000_600, fragment: back(blockFor("prod"), state) }).is, "refused");
    // (The same block on a link this tab did not ask for is told nothing of what it carries.)
    assert.deepEqual(takeReturn({ store: tab(), now: 1_000_500, fragment: back(twice, "A".repeat(43)) }), { is: "refused", words: NOT_ASKED_HERE });
});

// WHAT THE TAB KEEPS OF A REQUEST: the account, the value and when it runs out. The admin's touch is given to the
// node at the press and is kept nowhere in the page.
// FAULT: anything else kept with the request (a touch, a nonce, a box): whatever reads the tab's storage could have
// the node's vault act with it.
test("the tab keeps the account, the value and when the request runs out, and nothing else; a request that was not started is forgotten", () => {
    const store = tab();
    const state = ask(store, "prod", 1_000_000).searchParams.get("state");
    assert.deepEqual([...store.held.keys()], ["x-admin.handover-request"]);
    assert.deepEqual(JSON.parse(store.held.get("x-admin.handover-request")), { account: "prod", state, expires: 1_000_000 + REQUEST_LASTS_MS });
    // (What a caller hands over beside what is asked for is not kept either.)
    const other = tab();
    requestKeys({ store: other, random, now: 1, account: "prod", signIn: "https://supervisor.net.example", own: "https://x-admin.net.example", touch: { nonce: "n", box: "b" } });
    assert.deepEqual(Object.keys(JSON.parse(other.held.get("x-admin.handover-request"))).sort(), ["account", "expires", "state"]);
    // (And what comes back with the keys is the block and the value.)
    const got = takeReturn({ store, now: 1_000_500, fragment: back(blockFor("prod"), state) });
    assert.deepEqual(Object.keys(got).sort(), ["block", "is", "state", "text"]);
    assert.deepEqual(got.block.proof, PROOF);
    forgetRequest(other);
    assert.equal(other.held.size, 0);
});

// THE TAB LOADED AGAIN BEFORE THE HAND-OVER WENT THROUGH (a reload; a push that failed and a tab restored): it is on
// the hand-over's page with the keys that came back, where one press finishes it.
// FAULTS: the person back among the settings, to begin again from "Take" and make the keys again; keys kept for
// good, or shown again at another place of the page, or after the hand-over is done; anything of a touch kept.
test("the keys that came back are kept by the tab until the hand-over is done: a load at the hand-over's page gives them again, for ten minutes", () => {
    const store = tab();
    const state = ask(store, "prod", 1_000_000).searchParams.get("state");
    const taken = takeReturn({ store, now: 1_000_500, fragment: back(blockFor("prod"), state) });
    assert.equal(taken.is, "keys");
    assert.deepEqual(JSON.parse(store.held.get("x-admin.handover-returned")), { account: "prod", state, text: blockFor("prod"), expires: 1_000_500 + REQUEST_LASTS_MS });
    const again = keysTakenBefore({ store, now: 1_000_900, fragment: "#/handover" });
    assert.deepEqual([again.is, again.text, again.state, again.block.proof], ["keys", blockFor("prod"), state, PROOF]);
    // (And again: a load does not use them up.)
    assert.equal(keysTakenBefore({ store, now: 1_001_000, fragment: "#/handover" }).is, "keys");
    // At any other place of the page: nothing.
    for (const fragment of ["", "#/dashboard", "#/configuration", "#/handover?x=1"]) assert.deepEqual(keysTakenBefore({ store, now: 1_000_900, fragment }), { is: "nothing" });
    // As the page is loaded: the same, and the address is left alone.
    const replaced = [];
    const loaded = takeReturnOnLoadOf(store, "#/handover", 1_000_900, replaced);
    assert.equal(loaded.is, "keys");
    assert.deepEqual(replaced, []);
    // Ten minutes after they came back: nothing, and they are kept no longer.
    assert.equal(keysTakenBefore({ store, now: 1_000_500 + REQUEST_LASTS_MS, fragment: "#/handover" }).is, "keys");
    assert.deepEqual(keysTakenBefore({ store, now: 1_000_500 + REQUEST_LASTS_MS + 1, fragment: "#/handover" }), { is: "nothing" });
    assert.equal(store.held.has("x-admin.handover-returned"), false);
    // Done: forgotten.
    const done = tab();
    const state2 = ask(done).searchParams.get("state");
    takeReturn({ store: done, now: 1_000_500, fragment: back(blockFor("prod"), state2) });
    forgetKeys(done);
    assert.deepEqual(keysTakenBefore({ store: done, now: 1_000_600, fragment: "#/handover" }), { is: "nothing" });
    assert.equal(done.held.size, 0);
    // A new request: the keys of the one before are not finished any more.
    const next = tab();
    takeReturn({ store: next, now: 1_000_500, fragment: back(blockFor("prod"), ask(next).searchParams.get("state")) });
    ask(next);
    assert.deepEqual(keysTakenBefore({ store: next, now: 1_000_600, fragment: "#/handover" }), { is: "nothing" });
    // A refused return keeps nothing; and what is kept that is not the block is thrown away.
    const refusedTab = tab();
    takeReturn({ store: refusedTab, now: 1_000_500, fragment: back(blockFor("mallory"), ask(refusedTab).searchParams.get("state")) });
    assert.equal(refusedTab.held.has("x-admin.handover-returned"), false);
    const forged = tab();
    forged.setItem("x-admin.handover-returned", JSON.stringify({ account: "prod", state: "A".repeat(43), text: JSON.stringify({ account: "prod" }), expires: 1_000_500 + REQUEST_LASTS_MS }));
    assert.deepEqual(keysTakenBefore({ store: forged, now: 1_000_600, fragment: "#/handover" }), { is: "nothing" });
    assert.equal(forged.held.size, 0);
});

/** A tab whose request was answered: it keeps the keys that came back (taken at 1_000_500). */
const tabWithKeys = () => {
    const store = tab();
    const state = ask(store, "prod", 1_000_000).searchParams.get("state");
    assert.equal(takeReturn({ store, now: 1_000_500, fragment: back(blockFor("prod"), state) }).is, "keys");
    assert.equal(store.held.has("x-admin.handover-returned"), true);
    return { store, state };
};

// FAULT: the keys that came back left in the tab after the hand-over went through.
test("the keys that came back are kept no longer once the hand-over is done", () => {
    const { store } = tabWithKeys();
    forgetKeys(store);
    assert.equal(store.held.size, 0);
});

// FAULT: keys left in the tab for as long as it lives, because nobody loaded the hand-over's page again: removed
// only where they are read.
test("ten minutes after they came back the keys are kept no longer, wherever the page is, loaded again or left open", () => {
    // Left open: the page asks while it is open.
    const open = tabWithKeys().store;
    forgetOld(open, 1_000_500 + REQUEST_LASTS_MS);
    assert.equal(open.held.has("x-admin.handover-returned"), true, "gone before their time");
    forgetOld(open, 1_000_500 + REQUEST_LASTS_MS + 1);
    assert.equal(open.held.has("x-admin.handover-returned"), false);
    // Loaded again at another place of the page.
    const loaded = tabWithKeys().store;
    assert.equal(takeReturnOnLoadOf(loaded, "#/dashboard", 1_000_500 + REQUEST_LASTS_MS + 1, []).is, "nothing");
    assert.equal(loaded.held.has("x-admin.handover-returned"), false);
    // A clock put back, and what is not this page's record: gone too. Nothing kept: nothing done.
    const early = tabWithKeys().store;
    forgetOld(early, 1_000_499);
    assert.equal(early.held.has("x-admin.handover-returned"), false);
    const other = tab();
    other.setItem("x-admin.handover-returned", "not json");
    forgetOld(other, 5);
    assert.equal(other.held.size, 0);
    forgetOld(tab(), 5);
});

// FAULT: an admin signs out and the next person at this tab finds the keys (and a request) of a hand-over.
test("sign-out: nothing of a hand-over is kept by the tab, whether or not the node was reached", async () => {
    const { store } = tabWithKeys();
    ask(store);
    takeReturn({ store, now: 2_000_000, fragment: back(blockFor("prod"), "A".repeat(43)) });
    store.setItem("x-admin.handover-returned", "{}");
    assert.equal(store.held.size, 2);
    let asked = 0;
    await signOutForgetting(async () => void (asked += 1), store)();
    assert.equal(asked, 1, "the node was not asked to sign out");
    assert.equal(store.held.size, 0);
    // The node not reached: forgotten all the same, and the failure is the caller's to see.
    const down = tabWithKeys().store;
    await assert.rejects(signOutForgetting(async () => Promise.reject(new Error("unreachable")), down)(), /unreachable/);
    assert.equal(down.held.size, 0);
    // (A browser that gives no storage: the sign-out goes through.)
    await signOutForgetting(async () => undefined, undefined)();
    // (The same letting-go by itself.)
    const both = tabWithKeys().store;
    ask(both);
    both.setItem("x-admin.handover-returned", "{}");
    forgetHandover(both);
    assert.equal(both.held.size, 0);
});

// FAULT: the hand-over sent twice for one request (a page drawn twice; a retry racing the first).
test("the hand-over is finished by itself at most once for a request", () => {
    assert.equal(mayFinish("one-value"), true);
    assert.equal(mayFinish("one-value"), false);
    assert.equal(mayFinish("another-value"), true);
});

test("Open Home as the account: the network's sign-in page, for Home, with the name", () => {
    const to = new URL(homeAs("https://supervisor.net.example:8090", "prod"));
    assert.equal(`${to.origin}${to.pathname}`, "https://supervisor.net.example:8090/sign-in.html");
    assert.deepEqual(Object.fromEntries(to.searchParams), { app: "home", path: "/", step: "account", intent: "login", name: "prod" });
});
