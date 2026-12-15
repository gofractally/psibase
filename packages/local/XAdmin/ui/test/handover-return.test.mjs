// Taking the producer's account by a visit to the sign-in page and back:
// the request this page makes, and what it takes of a return.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import { generateKeyPairSync } from "node:crypto";
import test from "node:test";

import { NOT_ASKED_HERE, REQUEST_LASTS_MS, TOUCH_LASTS_MS, homeAs, mayFinish, requestKeys, takeReturn } from "../src/lib/handover-return.ts";

const der = (curve) => generateKeyPairSync("ec", { namedCurve: curve }).publicKey.export({ type: "spki", format: "der" });
const hex = (bytes) => Buffer.from(bytes).toString("hex");
const OWNER = der("prime256v1");
const ACTIVE = der("prime256v1");
const blockFor = (account) => JSON.stringify({ account, owner: { key: hex(OWNER), seq: "0" }, active: { key: hex(ACTIVE), seq: "0" } });

const tab = () => {
    const held = new Map();
    return { held, getItem: (k) => held.get(k) ?? null, setItem: (k, v) => void held.set(k, v), removeItem: (k) => void held.delete(k) };
};
let n = 0;
const random = (bytes) => bytes.fill(++n);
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
    assert.equal(store.held.size, 0, "the request is still kept");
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
test("the keys of a return are read strictly: exactly the block, two keys in DER of a curve the chain verifies, for the account asked for", () => {
    const OTHER = der("secp384r1");
    const block = (change) => JSON.stringify({ account: "prod", owner: { key: hex(OWNER), seq: "0" }, active: { key: hex(ACTIVE), seq: "0" }, ...change });
    const bad = {
        "a key of a curve the chain does not verify": block({ owner: { key: hex(OTHER), seq: "0" } }),
        "one key twice": block({ active: { key: hex(OWNER), seq: "0" } }),
        "a member nobody asked for": block({ also: 1 }),
        "a key with a member nobody asked for": block({ owner: { key: hex(OWNER), seq: "0", note: "x" } }),
        "a key that is not DER": block({ owner: { key: hex(OWNER).slice(0, -2), seq: "0" } }),
        "a key in capitals": block({ owner: { key: hex(OWNER).toUpperCase(), seq: "0" } }),
        "a number that is not digits": block({ owner: { key: hex(OWNER), seq: "0x0" } }),
        "no owner": JSON.stringify({ account: "prod", active: { key: hex(ACTIVE), seq: "0" } }),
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
});

// THE ADMIN'S TOUCH, taken at the Take press, comes back with the keys while it is good, and only then.
// FAULTS: a touch offered to the vault after its time (the vault refuses, and the person is told the hand-over
// failed); a touch that outlives the request it was taken for.
test("the touch taken at the press is given with the return while it is still good, and is gone with the request", () => {
    const touch = { nonce: "n", box: "b" };
    const asked = (store) => new URL(requestKeys({ store, random, now: 1_000_000, account: "prod", signIn: "https://supervisor.net.example", own: "https://x-admin.net.example", touch })).searchParams.get("state");
    let store = tab();
    let state = asked(store);
    const got = takeReturn({ store, now: 1_000_000 + TOUCH_LASTS_MS, fragment: back(blockFor("prod"), state) });
    assert.deepEqual([got.is, got.touch, got.state], ["keys", touch, state]);
    assert.equal(store.held.size, 0, "the touch is still in the tab's storage after the return");
    // (Later than the touch is good, within the request's ten minutes: the keys, and no touch.)
    store = tab();
    state = asked(store);
    const late = takeReturn({ store, now: 1_000_000 + TOUCH_LASTS_MS + 1, fragment: back(blockFor("prod"), state) });
    assert.deepEqual([late.is, late.touch], ["keys", undefined]);
    // (A request made with no touch, on a test node: none.)
    store = tab();
    assert.equal(takeReturn({ store, now: 1_000_500, fragment: back(blockFor("prod"), ask(store).searchParams.get("state")) }).touch, undefined);
    // (A refused return gives none, whatever the tab holds.)
    store = tab();
    asked(store);
    assert.deepEqual(takeReturn({ store, now: 1_000_500, fragment: back(blockFor("prod"), "A".repeat(43)) }), { is: "refused", words: NOT_ASKED_HERE });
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

test("a return with two secp256k1 keys, as the network's Vault makes for an account, is taken", () => {
    const store = tab();
    const state = ask(store).searchParams.get("state");
    const keys = JSON.stringify({ account: "prod", owner: { key: hex(der("secp256k1")), seq: "0" }, active: { key: hex(der("secp256k1")), seq: "0" } });
    assert.equal(takeReturn({ store, now: 1_000_500, fragment: back(keys, state) }).is, "keys");
});
