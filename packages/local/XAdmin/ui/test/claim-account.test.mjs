// CLAIMING THE PRODUCER'S ACCOUNT AFTER THE BOOT (src/lib/claim-account.ts;
// gofractally/psibase#2529). The node is stubbed at `fetch` and the
// passkey at `navigator.credentials`: what the page sends, what it pushes
// and what it shows are the page's own. Each test says the fault it is
// there to catch.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import crypto from "node:crypto";
import test from "node:test";

import {
    ALREADY_CLAIMED,
    CLAIM_TAG,
    PUSH_LIFE_MS,
    claimDesk,
    claimRun,
    claimStepFor,
    claimedWith,
    keyHex,
    readHanded,
    readStanding,
    signClaim,
    standingOf,
    touch,
    vaultClaimUrl,
    waitWords,
} from "../src/lib/claim-account.ts";
import { Step, createSteps } from "../src/lib/create-steps.ts";

const b64 = (bytes) => Buffer.from(bytes).toString("base64url");
const OWNER = { key: "3036301006072a8648ce3d020106052b8104000a032200" + "02" + "11".repeat(32), seq: "0" };
const ACTIVE = { key: "3036301006072a8648ce3d020106052b8104000a032200" + "03" + "22".repeat(32), seq: "0" };
const HANDED = { name: "danpro", owner: OWNER, active: ACTIVE };
const VAULT = "https://vault.node.example";

test("the steps of the Create flow: a name, the boot, the claim; no key is made, saved or typed back", () => {
    // (The fault: a key step left in the list, shown or skipped, on either template.)
    const steps = createSteps();
    assert.deepEqual(steps.filter((s) => !s.skip).map((s) => s.step), ["CHAIN_TYPE", "BLOCK_PRODUCER", "PRE_BOOT_CONFIRMATION", "BOOT", "CLAIM_ACCOUNT"]);
    for (const { step } of steps) assert.equal(/KEY/i.test(step), false, step);
    assert.equal(Object.values(Step).some((step) => /KEY/i.test(step)), false);
    // The claim comes after the boot, and cannot be stepped back from into a booted chain's boot.
    assert.equal(steps.at(-1).step, Step.Claim);
    assert.equal(steps.at(-1).noPrev, true);
});

test("the claim step is shown for the account the vault names while the chain says it is as the boot left it", () => {
    // (The fault: the step shown on the vault's word alone, which stays set after a claim and on a chain booted with a key.)
    assert.equal(standingOf("auth-delg", "root"), "unclaimed");
    assert.equal(standingOf("auth-delg", "someone"), "claimed");
    assert.equal(standingOf("auth-delg", undefined), "claimed");
    assert.equal(standingOf("auth-sig", undefined), "claimed");
    assert.equal(standingOf("auth-any", "root"), "claimed");
    assert.equal(standingOf(undefined, undefined), "missing");
    assert.equal(claimStepFor("danpro", "unclaimed"), "danpro");
    assert.equal(claimStepFor("danpro", "claimed"), undefined);
    assert.equal(claimStepFor("danpro", "missing"), undefined);
    assert.equal(claimStepFor("danpro", undefined), undefined);
    assert.equal(claimStepFor(null, "unclaimed"), undefined);
    assert.equal(claimStepFor(undefined, "unclaimed"), undefined);
});

/** A chain at `fetch`: what `accounts`, `auth-delg` and `auth-sig` answer for one account. */
const chainAt = ({ authService, owner, record }) => {
    const asked = [];
    const ask = async (url, init) => {
        asked.push({ url, query: init.body });
        const data = url.includes("accounts.")
            ? { getAccount: authService ? { authService } : null }
            : url.includes("auth-delg.")
              ? { owner: owner ? { owner } : null }
              : { account: record ?? null };
        return new Response(JSON.stringify({ data }), { status: 200 });
    };
    return { ask, asked, url: (service) => `https://${service}.node.example/graphql` };
};

test("the account's standing is read from the chain: its auth service, and on auth-delegate its owner", async () => {
    // (The fault: any account on auth-delegate taken for unclaimed; an account that is not there taken for unclaimed.)
    const of = async (world) => readStanding(world.ask, world.url, "danpro");
    const boot = chainAt({ authService: "auth-delg", owner: "root" });
    assert.equal(await of(boot), "unclaimed");
    assert.deepEqual(boot.asked.map((a) => a.url), ["https://accounts.node.example/graphql", "https://auth-delg.node.example/graphql"]);
    for (const a of boot.asked) assert.ok(a.query.includes('"danpro"'), a.query);
    assert.equal(await of(chainAt({ authService: "auth-delg", owner: "alice" })), "claimed");
    assert.equal(await of(chainAt({ authService: "auth-delg" })), "claimed");
    assert.equal(await of(chainAt({ authService: "auth-sig" })), "claimed");
    assert.equal(await of(chainAt({})), "missing");
    // Not known is not unclaimed: a chain that cannot be asked is an error.
    await assert.rejects(readStanding(async () => new Response("no", { status: 503 }), boot.url, "danpro"), /could not be asked/);
    await assert.rejects(readStanding(async () => new Response(JSON.stringify({ errors: [{ message: "nope" }] }), { status: 200 }), boot.url, "danpro"), /nope/);
});

test("whether a claimed account was claimed with the keys handed over is read from auth-sig, however it writes a key", async () => {
    // (The fault: any claimed account taken for this claim's success.)
    const pem = (hex) => `-----BEGIN PUBLIC KEY-----\n${Buffer.from(hex, "hex").toString("base64")}\n-----END PUBLIC KEY-----\n`;
    assert.equal(keyHex(pem(OWNER.key)), OWNER.key);
    assert.equal(keyHex(OWNER.key.toUpperCase()), OWNER.key);
    const mine = chainAt({ record: { owner: { key: pem(OWNER.key), seq: "0" }, active: { key: ACTIVE.key, seq: 0 } } });
    assert.equal(await claimedWith(mine.ask, mine.url, HANDED), true);
    const others = chainAt({ record: { owner: { key: ACTIVE.key, seq: "0" }, active: { key: ACTIVE.key, seq: "0" } } });
    assert.equal(await claimedWith(others.ask, others.url, HANDED), false);
    const otherSeq = chainAt({ record: { owner: { key: OWNER.key, seq: "1" }, active: { key: ACTIVE.key, seq: "0" } } });
    assert.equal(await claimedWith(otherSeq.ask, otherSeq.url, HANDED), false);
    assert.equal(await claimedWith(chainAt({}).ask, mine.url, HANDED), false);
});

/**
 * A node's x-admin at `fetch` and an admin passkey: the challenge is a real
 * P-256 key of the "node", `signed` is what the vault answers each ask
 * with, in turn (a function is called; a string is a refusal).
 */
const node = (signed) => {
    const sent = [];
    const challenges = [];
    let touches = 0;
    const ask = async (path, init) => {
        const body = init.body ? JSON.parse(init.body) : undefined;
        sent.push({ path, body, credentials: init.credentials });
        if (path === "/vault/challenge") {
            const ecdh = crypto.createECDH("prime256v1");
            ecdh.generateKeys();
            const c = { publicKey: b64(ecdh.getPublicKey()), nonce: b64(crypto.randomBytes(32)), rpId: "x-admin.node.example", credentialId: b64(Buffer.from("credential-one")) };
            challenges.push(c);
            return new Response(JSON.stringify(c), { status: 200 });
        }
        if (path === "/vault/claim-account") {
            const next = signed.shift();
            const answer = typeof next === "function" ? next() : next;
            if (typeof answer === "string") return new Response(JSON.stringify({ error: answer }), { status: 403 });
            return new Response(answer, { status: 200, headers: { "Content-Type": "application/octet-stream" } });
        }
        return new Response("{}", { status: 404 });
    };
    const passkeys = {
        get: async (options) => {
            ++touches;
            passkeys.asked = options.publicKey;
            return {
                rawId: new Uint8Array([1]).buffer,
                response: { clientDataJSON: new ArrayBuffer(0), authenticatorData: new ArrayBuffer(0), signature: new ArrayBuffer(0) },
                getClientExtensionResults: () => (passkeys.noSecret ? {} : { prf: { results: { first: new Uint8Array(32).fill(7).buffer } } }),
            };
        },
        create: async () => assert.fail("no passkey is made on the admin page for a claim"),
    };
    return { ask, sent, challenges, passkeys, touches: () => touches };
};

/** The page's wiring of a claim (src/components/claim-account.tsx), with a chain whose answers a test sets. */
const claim = (n, chain) => {
    const pushed = [];
    const views = [];
    let now = 0;
    const world = {
        touch: () => touch(n.ask, n.passkeys),
        sign: (handed, touched) => signClaim(n.ask, handed, touched),
        push: async (bytes) => (pushed.push(bytes), chain.push.length ? chain.push.shift() : { actionTraces: [] }),
        standing: async () => chain.standing,
        claimedWith: async () => chain.mine ?? false,
        now: () => now,
    };
    const run = claimRun(HANDED, world, (view) => views.push(view));
    return { run, pushed, views, advance: (ms) => (now += ms) };
};

test("the claim: one touch, the route asked with exactly what the Vault's window handed over, and exactly the bytes it answered pushed", async () => {
    // (The faults: a member of the Vault's message passed on; the acting passkey named in the body; the touch not of
    // a fresh challenge; the transaction rebuilt, re-encoded or cut on its way to the push.)
    const bytes = Uint8Array.from({ length: 300 }, (_, i) => (i * 7) % 256);
    const n = node([bytes]);
    let handed;
    const desk = claimDesk({ account: "danpro", vaultOrigin: VAULT, opened: () => vaultWindow, standing: async () => "unclaimed", onHanded: (h) => (handed = h) });
    const vaultWindow = { postMessage: () => undefined };
    desk.onMessage({ origin: VAULT, source: vaultWindow, data: { [CLAIM_TAG]: 1, n: 2, ask: "keys", ...HANDED, owner: { ...OWNER, secret: "aa" }, root: "bb", credential: "cc" } });
    assert.deepEqual(handed, HANDED);

    const c = claim(n, { push: [], standing: "unclaimed" });
    assert.deepEqual(await c.run.confirm(), { phase: "done" });
    assert.equal(n.touches(), 1);
    // The passkey asked is the session's, for its secret, on the vault's challenge
    assert.deepEqual(Buffer.from(n.passkeys.asked.allowCredentials[0].id).toString(), "credential-one");
    assert.equal(b64(n.passkeys.asked.challenge), n.challenges[0].nonce);
    assert.ok(n.passkeys.asked.extensions.prf.eval.first.length > 0);
    assert.deepEqual(n.sent.map((s) => s.path), ["/vault/challenge", "/vault/claim-account"]);
    const body = n.sent[1].body;
    assert.deepEqual(Object.keys(body).sort(), ["account", "active", "owner", "touch"]);
    assert.deepEqual({ account: body.account, owner: body.owner, active: body.active }, { account: "danpro", owner: OWNER, active: ACTIVE });
    assert.deepEqual(Object.keys(body.touch).sort(), ["box", "nonce"]);
    assert.equal(body.touch.nonce, n.challenges[0].nonce);
    // A box: the sender's point (65), a nonce (12), the 32 sealed bytes and the tag (16)
    assert.equal(Buffer.from(body.touch.box, "base64url").length, 65 + 12 + 32 + 16);
    assert.equal(n.sent[1].credentials, "same-origin");
    assert.equal(c.pushed.length, 1);
    assert.deepEqual(c.pushed[0], bytes);
    assert.deepEqual(c.views.map((v) => v.doing ?? v.phase), ["touch", "signing", "pushing", "done"]);
});

test("on a test node the claim asks for no passkey and sends no touch; on any other node the touch is always sent", async () => {
    // (The faults: a passkey prompt on a node that has none; the touch left out on a node that is not a test node.)
    const bytes = new Uint8Array([5, 5]);
    const n = node([bytes]);
    const pushed = [];
    const run = claimRun(
        HANDED,
        { touch: async () => undefined, sign: (handed, touched) => signClaim(n.ask, handed, touched), push: async (b) => (pushed.push(b), { actionTraces: [] }), standing: async () => "unclaimed", claimedWith: async () => false, now: () => 0 },
        () => undefined,
    );
    assert.deepEqual(await run.confirm(), { phase: "done" });
    assert.equal(n.touches(), 0);
    assert.deepEqual(n.sent.map((s) => s.path), ["/vault/claim-account"]);
    assert.deepEqual(n.sent[0].body, { account: "danpro", owner: OWNER, active: ACTIVE });
    assert.deepEqual(pushed, [bytes]);
    // With a touch in hand the body always has it
    const m = node([bytes]);
    await signClaim(m.ask, HANDED, { nonce: "nn", box: "bb" });
    assert.deepEqual(m.sent[0].body.touch, { nonce: "nn", box: "bb" });
});

test("a refused push is a failure in the node's words with Try again, which sends the same bytes again and asks for no second touch", async () => {
    // (The fault: a failure with nothing to press; Try again asking the vault anew, or pushing other bytes.)
    const bytes = new Uint8Array([9, 8, 7]);
    const n = node([bytes, () => assert.fail("the vault is not asked again")]);
    const c = claim(n, { push: [{ actionTraces: [], error: "service 'transact' aborted with message: no room in this block" }], standing: "unclaimed" });
    const failed = await c.run.confirm();
    assert.deepEqual(failed, { phase: "failed", step: "Sending the claim", words: "service 'transact' aborted with message: no room in this block", lines: undefined });
    c.advance(5_000);
    assert.deepEqual(await c.run.confirm(), { phase: "done" });
    assert.equal(n.touches(), 1);
    assert.deepEqual(c.pushed, [bytes, bytes]);
});

test("what the vault or the passkey refuses is said in its words, with Try again, and nothing is pushed", async () => {
    // (The fault: a refusal swallowed, or shown as a status number.)
    const n = node(["danpro was claimed with other keys a moment ago: that claim is the only one for another 151 seconds", new Uint8Array([1])]);
    const c = claim(n, { push: [], standing: "unclaimed" });
    assert.deepEqual(await c.run.confirm(), { phase: "failed", step: "Signing the claim", words: "danpro was claimed with other keys a moment ago: that claim is the only one for another 151 seconds" });
    assert.deepEqual(c.pushed, []);
    assert.deepEqual(await c.run.confirm(), { phase: "done" });
    // A passkey that gives no secret: no box, no request to the vault
    const none = node([new Uint8Array([1])]);
    none.passkeys.noSecret = true;
    const d = claim(none, { push: [], standing: "unclaimed" });
    const view = await d.run.confirm();
    assert.equal(view.phase, "failed");
    assert.match(view.words, /cannot unlock the node's keys/);
    assert.deepEqual(none.sent.map((s) => s.path), ["/vault/challenge"]);
});

test("a claim that ran out of time is asked for anew, and if the vault still answers the old one the person is told how long to wait: nothing loops", async () => {
    // (The fault: stale bytes pushed again and again; the vault asked in a loop; a wait with no number.)
    const first = new Uint8Array([1, 1, 1]);
    const second = new Uint8Array([2, 2, 2]);
    const n = node([first, first, second]);
    const c = claim(n, { push: [{ actionTraces: [], error: "the block it names is too old" }], standing: "unclaimed" });
    assert.equal((await c.run.confirm()).phase, "failed");
    c.advance(PUSH_LIFE_MS + 20_000); // 120 s after the vault signed
    const wait = await c.run.confirm();
    assert.deepEqual(wait, { phase: "failed", step: "Signing the claim", words: waitWords(60) });
    assert.equal(n.touches(), 2);
    assert.deepEqual(c.pushed, [first]);
    c.advance(61_000);
    assert.deepEqual(await c.run.confirm(), { phase: "done" });
    assert.equal(n.touches(), 3);
    assert.deepEqual(c.pushed, [first, second]);
});

test("a push refused because the account has keys already: done if they are the ones handed over, and otherwise said as already claimed, with no Try again", async () => {
    // (The fault: a claim whose answer was lost shown as failed; another's claim shown as this one's success.)
    const refusedPush = () => ({ actionTraces: [], error: "account already uses auth-sig: use setActive or requestOwnerChange" });
    const mine = claim(node([new Uint8Array([1])]), { push: [refusedPush()], standing: "claimed", mine: true });
    assert.deepEqual(await mine.run.confirm(), { phase: "done" });
    const n = node([new Uint8Array([1]), () => assert.fail("not asked again")]);
    const other = claim(n, { push: [refusedPush()], standing: "claimed", mine: false });
    assert.deepEqual(await other.run.confirm(), { phase: "already" });
    assert.deepEqual(await other.run.confirm(), { phase: "already" });
    assert.equal(n.touches(), 1);
    assert.equal(other.pushed.length, 1);
    assert.match(ALREADY_CLAIMED, /already been claimed/);
});

test("two presses are one claim", async () => {
    // (The fault: a double press asking for two touches and pushing twice.)
    const n = node([new Uint8Array([4])]);
    const c = claim(n, { push: [], standing: "unclaimed" });
    const [a, b] = await Promise.all([c.run.confirm(), c.run.confirm()]);
    assert.deepEqual([a, b], [{ phase: "done" }, { phase: "done" }]);
    assert.equal(n.touches(), 1);
    assert.equal(c.pushed.length, 1);
});

test("the Vault's window: only the window this page opened, on the Vault's origin, is heard and answered", async () => {
    // (The faults: any window's message taken for the Vault's; an answer posted to "*"; keys of another name passed on;
    // the Vault's window left waiting when the claim is done.)
    const posted = [];
    const vaultWindow = { postMessage: (data, origin) => posted.push({ data, origin }) };
    const handed = [];
    const desk = claimDesk({ account: "danpro", vaultOrigin: VAULT, opened: () => vaultWindow, standing: async () => "unclaimed", onHanded: (h) => handed.push(h) });
    const keys = { [CLAIM_TAG]: 1, n: 5, ask: "keys", ...HANDED };
    desk.onMessage({ origin: "https://evil.example", source: vaultWindow, data: keys });
    desk.onMessage({ origin: VAULT, source: { another: true }, data: keys });
    desk.onMessage({ origin: VAULT, source: vaultWindow, data: { ...keys, [CLAIM_TAG]: undefined } });
    desk.onMessage({ origin: VAULT, source: vaultWindow, data: { [CLAIM_TAG]: 1, n: 1, ask: "begin", name: "other" } });
    await new Promise((r) => setTimeout(r, 2));
    assert.deepEqual(handed, []);
    assert.deepEqual(posted, []);

    desk.onMessage({ origin: VAULT, source: vaultWindow, data: { [CLAIM_TAG]: 1, n: 1, ask: "begin", name: "danpro" } });
    await new Promise((r) => setTimeout(r, 2));
    assert.deepEqual(posted, [{ data: { standing: "unclaimed", name: "danpro", [CLAIM_TAG]: 1, n: 1 }, origin: VAULT }]);
    // Keys for another name, or that are not keys: refused in words, not passed on
    desk.onMessage({ origin: VAULT, source: vaultWindow, data: { ...keys, n: 4, name: "other" } });
    desk.onMessage({ origin: VAULT, source: vaultWindow, data: { ...keys, n: 4, owner: { key: "XYZ", seq: "0" } } });
    assert.deepEqual(handed, []);
    assert.equal(posted.length, 3);
    assert.equal(posted[2].data.claimed, false);
    desk.onMessage({ origin: VAULT, source: vaultWindow, data: keys });
    assert.deepEqual(handed, [HANDED]);
    // A failure that can be tried again here is this page's to show: the Vault's window goes on waiting
    assert.equal(posted.length, 3);
    desk.settle({ claimed: true });
    assert.deepEqual(posted[3], { data: { claimed: true, [CLAIM_TAG]: 1, n: 5 }, origin: VAULT });
    // Asked again after it is done (its wait ran out): the answer it missed, and no second claim
    desk.onMessage({ origin: VAULT, source: vaultWindow, data: { ...keys, n: 6 } });
    assert.deepEqual(posted[4], { data: { claimed: true, [CLAIM_TAG]: 1, n: 6 }, origin: VAULT });
    assert.equal(handed.length, 1);
    for (const p of posted) assert.equal(p.origin, VAULT);
});

test("what the Vault's window is handed over as is a name and two public keys, and the address opened is the Vault's claim mode", () => {
    assert.deepEqual(readHanded({ ...HANDED, extra: 1 }, "danpro"), HANDED);
    assert.equal(readHanded({ ...HANDED, active: { key: ACTIVE.key, seq: 0 } }, "danpro"), undefined);
    assert.equal(readHanded({ ...HANDED, owner: { key: OWNER.key.toUpperCase(), seq: "0" } }, "danpro"), undefined);
    assert.equal(readHanded(HANDED, "other"), undefined);
    assert.equal(readHanded(null, "danpro"), undefined);
    assert.equal(vaultClaimUrl(VAULT, "danpro"), "https://vault.node.example/passkey.html?do=claim&account=danpro");
});
