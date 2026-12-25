// THE SECRET KEY'S 32 BYTES STAND WHERE THE PASSKEY'S PRF ANSWER STANDS
// (gofractally/psibase#3019; rust/node/psinode/VAULT.md, section 2).
//
// What the node's vault is shown is the unlock secret, in a box to a
// challenge of its own. This holds the page to one thing: the SAME 32
// bytes, given by a passkey (its PRF answer) or typed as a secret key, put
// the SAME unlock secret in that box, by the same code, so that the vault
// cannot tell the two apart. And to what the route's own rules add: a key
// is asked for again at each change, is wiped when it was used, and is in
// no request and no error.
//
// The node here is a small stand-in made in this file (NOT the node's
// code): it opens the box as the vault does (`open_box`) and takes a
// change only if what was in it is the admin's unlock secret.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import crypto from "node:crypto";
import { readFileSync } from "node:fs";
import test from "node:test";

import * as login from "../src/lib/admin-login.ts";
import { readKey, writeKey } from "../src/lib/admin-key.ts";
import { PRF_INPUT } from "../src/lib/vault-box.ts";
import { vaultAdmin } from "../src/lib/vault-admin.ts";
import { keyRoute } from "../src/lib/admin-key-route.ts";
import { adminLoginStandIn } from "../e2e/admin-login-standin.mjs";
import { nodeCurve } from "./fixtures/admin-key/node-curve.mjs";

const { fromBase64Url, toBase64Url } = login;

const hex = (bytes) => Buffer.from(bytes).toString("hex");

/** The 32 bytes of the vault crate's own vector (psinode-vault tests.rs, `the_pages_vectors`): `unlock_secret(&[0x66; 32])`. */
const BYTES = new Uint8Array(32).fill(0x66);
const VECTOR_U = "32f8c80765f8ad5cf66a3324b1f95747ec963a95e85f4e0367e1433a0c0cb97e";
/** Those 32 bytes as the text a person keeps. */
const KEY_TEXT = "KzemDKfhswSFieJS1XgU29YjknoABw1wW8BjeXVA3eAnkWMXJ7Di";

const UNLOCK_BOX = Buffer.from("psibase node vault unlock box v1");
/** The vault's `open_box`: what was sealed to `key` with `context`, or nothing. */
const openBox = (key, context, boxed) => {
    try {
        const sender = boxed.subarray(0, 65);
        const aes = crypto.hkdfSync("sha256", key.computeSecret(sender), context, Buffer.concat([UNLOCK_BOX, sender, key.getPublicKey()]), 32);
        const cipher = crypto.createDecipheriv("aes-256-gcm", Buffer.from(aes), boxed.subarray(65, 77));
        cipher.setAAD(context);
        cipher.setAuthTag(boxed.subarray(boxed.length - 16));
        return Buffer.concat([cipher.update(boxed.subarray(77, boxed.length - 16)), cipher.final()]);
    } catch {
        return undefined;
    }
};

const CREDENTIAL = crypto.randomBytes(16);

/** A passkey device whose PRF answer for the vault's input is exactly `answer`. */
const device = (answer) => {
    const asked = [];
    return {
        asked,
        create: async () => {
            throw new Error("a touch makes no passkey");
        },
        get: async ({ publicKey }) => {
            asked.push(publicKey);
            assert.deepEqual(new Uint8Array(publicKey.extensions.prf.eval.first), new Uint8Array(PRF_INPUT));
            return { rawId: CREDENTIAL.buffer, response: {}, getClientExtensionResults: () => ({ prf: { results: { first: Uint8Array.from(answer).buffer } } }) };
        },
    };
};

/** x-admin's vault routes, as far as a touch needs them. `admin`: the unlock secret (hex) the vault's admin has. */
const node = (admin = VECTOR_U) => {
    const n = { requests: [], secrets: new Map(), challenges: [], opened: [] };
    const view = () => ({ state: "unlocked", development: false, admins: [], keys: [], secrets: [...n.secrets.keys()] });
    const json = (status, body) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
    n.fetch = async (address, init = {}) => {
        const text = typeof init.body === "string" ? init.body : "";
        const body = text ? JSON.parse(text) : undefined;
        n.requests.push({ method: init.method ?? "GET", address, body, text });
        if (address === "/vault") return json(200, view());
        if (address === "/vault/challenge") {
            if (n.silent) return json(503, { error: "the node's vault gave no challenge" });
            const key = crypto.createECDH("prime256v1");
            key.generateKeys();
            const nonce = crypto.randomBytes(32);
            n.challenges.push({ key, nonce });
            return json(200, { publicKey: toBase64Url(key.getPublicKey()), nonce: toBase64Url(nonce), rpId: "x-admin.psibase.localhost", credentialId: toBase64Url(CREDENTIAL) });
        }
        // The vault's own check: a challenge of its own, good once, and the box opens to the admin's unlock secret.
        const index = n.challenges.findIndex((c) => body.touch && toBase64Url(c.nonce) === body.touch.nonce);
        if (index < 0) return json(403, { error: "this passkey cannot unlock the node's vault" });
        const [challenge] = n.challenges.splice(index, 1);
        const opened = openBox(challenge.key, challenge.nonce, Buffer.from(fromBase64Url(body.touch.box)));
        n.opened.push(opened ? hex(opened) : undefined);
        if (!opened || hex(opened) !== admin) return json(403, { error: "this passkey cannot unlock the node's vault" });
        const method = address.replace("/vault/", "");
        if (method === "set-secret") n.secrets.set(body.label, body.value);
        if (method === "remove-secret") n.secrets.delete(body.label);
        return json(200, view());
    };
    return n;
};

/** Someone who gives the key when asked: `text` each time, read as the page reads it. `given`: the arrays that were handed over. */
const person = (text = KEY_TEXT) => {
    const given = [];
    const ask = async () => {
        const key = await readKey(text);
        given.push(key);
        return key;
    };
    return { ask, given };
};

/** Whether anything that was sent holds these bytes, in any form a page would write them. */
const sentAnywhere = (requests, bytes) => {
    const all = requests.map((r) => `${r.address} ${r.text}`).join("\n");
    return [hex(bytes), Buffer.from(bytes).toString("base64url"), Buffer.from(bytes).toString("base64")].some((form) => all.includes(form));
};

test("the text of the vector's 32 bytes is the key this test types", async () => {
    assert.equal(await writeKey(Uint8Array.from(BYTES)), KEY_TEXT);
    assert.equal(hex(await readKey(KEY_TEXT)), hex(BYTES));
});

test("the same 32 bytes from a passkey and from a secret key put the same unlock secret before the vault", async () => {
    const n = node();
    const vault = vaultAdmin(n.fetch);
    const keys = device(BYTES);
    const typed = person();

    // The passkey's way, as it is today: one touch.
    const byPasskey = await vault.touch(keys);
    // The key's way: the key is asked for, and its 32 bytes go where the passkey's answer went.
    const byKey = await vault.touchByKey(typed.ask);

    // What each sent is the same message: the nonce of a challenge of the node's and a box, base64url, and no more.
    for (const touch of [byPasskey, byKey]) {
        assert.deepEqual(Object.keys(touch).sort(), ["box", "nonce"]);
        assert.equal(fromBase64Url(touch.box).length, 125);
        assert.equal(fromBase64Url(touch.nonce).length, 32);
    }
    // And the node finds the same thing in both boxes, byte for byte: the unlock secret the vault's own crate
    // gives for these 32 bytes. (The faults: the key hashed or stretched first; the key itself sealed; another
    // label in the derivation; a box for another purpose or bound to another nonce, which would not open.)
    const opened = [];
    for (const [touch, challenge] of [
        [byPasskey, n.challenges[0]],
        [byKey, n.challenges[1]],
    ]) {
        assert.equal(touch.nonce, toBase64Url(challenge.nonce), "the box is not for the challenge the node gave");
        opened.push(hex(openBox(challenge.key, challenge.nonce, Buffer.from(fromBase64Url(touch.box))) ?? []));
    }
    assert.equal(opened[0], VECTOR_U);
    assert.equal(opened[1], VECTOR_U);
    assert.equal(opened[1], opened[0]);
    // (A box is new each time: its sender's key and nonce are. Only what is in it is the same.)
    assert.notEqual(byKey.box, byPasskey.box);
    // The passkey was asked once; the person was asked for the key once.
    assert.equal(keys.asked.length, 1);
    assert.equal(typed.given.length, 1);
});

test("a change to the vault by secret key is taken by the node exactly as the passkey's is", async () => {
    // One node, whose vault's admin is the unlock secret of these 32 bytes: it cannot tell who touched.
    const n = node();
    const vault = vaultAdmin(n.fetch);
    const typed = person();
    let view = await vault.change("set-secret", "x-signup.github", { passkeys: device(BYTES), development: false, value: "set-by-passkey" });
    assert.deepEqual(view.secrets, ["x-signup.github"]);
    view = await vault.change("set-secret", "x-signup.google", { key: typed.ask, development: false, value: "set-by-key" });
    assert.deepEqual(view.secrets, ["x-signup.github", "x-signup.google"]);
    assert.equal(n.secrets.get("x-signup.google"), "set-by-key");
    assert.deepEqual(n.opened, [VECTOR_U, VECTOR_U]);
    // The two requests have the same members: the label, the value and the touch.
    const [first, second] = n.requests.filter((r) => r.address === "/vault/set-secret");
    assert.deepEqual(Object.keys(second.body).sort(), Object.keys(first.body).sort());
    assert.deepEqual(Object.keys(second.body.touch).sort(), ["box", "nonce"]);
    // A touch is good once: the key's, sent again, is refused as the passkey's is.
    const again = await n.fetch("/vault/remove-secret", { method: "POST", body: JSON.stringify({ label: "x-signup.google", touch: second.body.touch }) });
    assert.equal(again.status, 403);
    assert.ok(n.secrets.has("x-signup.google"));
});

test("each change asks for the key again, and the bytes are wiped when they were used", async () => {
    const n = node();
    const vault = vaultAdmin(n.fetch);
    const typed = person();
    await vault.change("set-secret", "x-signup.github", { key: typed.ask, development: false, value: "v" });
    await vault.change("remove-secret", "x-signup.github", { key: typed.ask, development: false });
    await vault.change("prepare", "node.block-signing", { key: typed.ask, development: false });
    // (The fault: the key, or the box made from it, kept for the next change.)
    assert.equal(typed.given.length, 3, "the key was not asked for at each change");
    assert.equal(n.requests.filter((r) => r.address === "/vault/challenge").length, 3);
    assert.equal(new Set(n.requests.filter((r) => r.body?.touch).map((r) => r.body.touch.box)).size, 3);
    for (const key of typed.given) assert.equal(hex(key), "00".repeat(32), "a key was not wiped after its touch");
});

test("the key and the unlock secret are in no request", async () => {
    const n = node();
    const vault = vaultAdmin(n.fetch);
    await vault.change("set-secret", "x-signup.github", { key: person().ask, development: false, value: "v" });
    await vault.touchByKey(person().ask);
    // (A change is two requests, the challenge and the change; a touch by itself is the challenge.)
    assert.equal(n.requests.length, 3);
    assert.equal(sentAnywhere(n.requests, BYTES), false, "the key was sent");
    assert.equal(sentAnywhere(n.requests, Buffer.from(VECTOR_U, "hex")), false, "the unlock secret was sent in the clear");
    assert.equal(n.requests.some((r) => `${r.address} ${r.text}`.includes(KEY_TEXT)), false, "the key's text was sent");
    // (Every request is a path on the page's own host, and none carries anything in its address.)
    for (const r of n.requests) assert.match(r.address, /^\/vault(\/[a-z-]+)?$/);
});

test("a key that is not the admin's changes nothing: said of a key, nothing of the key in the words, and the bytes wiped", async () => {
    const n = node();
    const vault = vaultAdmin(n.fetch);
    const other = person("KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617");
    // The vault's sentence names a passkey (it cannot tell which it was shown): the page, which sent a key, says it of the key.
    await assert.rejects(
        vault.change("set-secret", "x-signup.github", { key: other.ask, development: false, value: "do-not-say-this" }),
        (e) => e instanceof login.AdminLoginError && e.status === 403 && e.message === login.KEY_WRONG && !e.message.includes("do-not-say-this") && !e.message.includes("KwdMAj"),
    );
    // (The passkey's way says the vault's sentence as it is, as before.)
    await assert.rejects(
        vault.change("set-secret", "x-signup.github", { passkeys: device(new Uint8Array(32).fill(7)), development: false, value: "v" }),
        (e) => e.status === 403 && e.message === "this passkey cannot unlock the node's vault",
    );
    assert.equal(n.secrets.size, 0);
    assert.equal(hex(other.given[0]), "00".repeat(32));
    // The node gave no challenge: said in its words, nothing sent after, and the key wiped all the same.
    n.silent = true;
    const typed = person();
    const before = n.requests.length;
    await assert.rejects(vault.change("set-secret", "x-signup.github", { key: typed.ask, development: false, value: "v" }), (e) => e.status === 503 && e.message === "the node's vault gave no challenge");
    assert.deepEqual(n.requests.slice(before).map((r) => r.address), ["/vault/challenge"]);
    assert.equal(hex(typed.given[0]), "00".repeat(32));
});

test("the person closes the box, or what they type is no key: nothing is sent", async () => {
    const n = node();
    const vault = vaultAdmin(n.fetch);
    // Closed: the same kind of error as a passkey prompt that was closed, so that a page says "nothing was changed".
    const closed = Object.assign(new Error("The secret key was not given."), { name: "AbortError" });
    await assert.rejects(vault.change("set-secret", "x-signup.github", { key: () => Promise.reject(closed), development: false, value: "v" }), (e) => e === closed && login.wasCancelled(e));
    // Not 32 bytes: never sealed, never sent.
    for (const not of [undefined, new Uint8Array(31), new Uint8Array(33), "KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617"])
        await assert.rejects(vault.touchByKey(async () => not), (e) => /secret key/.test(e.message), String(not));
    assert.equal(n.requests.length, 0, "the node was asked before the key was had");
    assert.equal(n.secrets.size, 0);
    // A name that is not one is refused before the key is asked for.
    const typed = person();
    await assert.rejects(vault.change("set-secret", "github", { key: typed.ask, development: false, value: "v" }), /name in the vault/);
    assert.equal(typed.given.length, 0);
});

test("on a test node no key is asked for, as no passkey is", async () => {
    const n = node();
    const real = n.fetch;
    // (A test node's vault asks for no touch: the stand-in takes the change as it comes.)
    n.fetch = async (address, init = {}) => {
        if (address !== "/vault/set-secret") return real(address, init);
        n.requests.push({ address, body: JSON.parse(init.body) });
        return new Response(JSON.stringify({ state: "unlocked", development: true, keys: [], secrets: ["x-signup.github"] }), { status: 200 });
    };
    const typed = person();
    const view = await vaultAdmin(n.fetch).change("set-secret", "x-signup.github", { key: typed.ask, development: true, value: "v" });
    assert.deepEqual(view.secrets, ["x-signup.github"]);
    assert.equal(typed.given.length, 0);
    assert.deepEqual(Object.keys(n.requests.at(-1).body).sort(), ["label", "value"]);
});

// ------------------------------------------------ what the page shows for a node whose admin is a key

test("the node says whether its admin is a passkey or a secret key, and the sign-in screen's one sentence follows", () => {
    const state = (o) => login.parseState({ enrolled: true, armed: false, signedIn: false, authorized: false, rpId: "x-admin.node.example", rootHost: "node.example", ...o });
    // Said by the node; a node that does not say it has a passkey (or none), as every node before this had.
    assert.equal(state({ keyAdmin: true }).keyAdmin, true);
    assert.equal(state({}).keyAdmin, false);
    for (const not of ["true", 1, null, {}]) assert.equal(state({ keyAdmin: not }).keyAdmin, false);
    // Which screen is shown does not turn on it: a node with an admin shows the way in, and nothing else.
    assert.equal(login.screenFor(state({ keyAdmin: true })), "sign-in");
    assert.equal(login.screenFor(state({ keyAdmin: true, signedIn: true, authorized: true })), "admin");
    assert.equal(login.gateScreen(state({ keyAdmin: true, signedIn: true, authorized: true }), { state: "locked", development: false }), "sign-in");

    // Signed in and the vault is locked: the sentence names what unlocks it.
    assert.equal(login.LOCKED_KEY, "This node is locked. Sign in with the secret key to unlock it.");
    assert.equal(login.lockedWords(state({ keyAdmin: true, signedIn: true }), undefined), login.LOCKED_KEY);
    assert.equal(login.lockedWords(state({ signedIn: true }), undefined), login.LOCKED);
    assert.equal(login.lockedWords(state({ keyAdmin: true }), undefined), undefined);
});

test("what the vault says of a key is said of a key: its sentence about a passkey is not shown to someone who has none", () => {
    // The vault cannot tell the two routes apart, so its refusal names a passkey. The page knows which it sent.
    assert.equal(login.KEY_WRONG, "This is not the secret key of this node's admin.");
    for (const said of ["this passkey cannot unlock the node's vault", "This passkey cannot unlock the node's vault."]) assert.equal(login.keyWords(said), login.KEY_WRONG);
    for (const said of ["this passkey was removed from the node's vault", "This passkey was removed from the node's vault."]) assert.equal(login.keyWords(said), login.KEY_REMOVED);
    assert.equal(login.KEY_REMOVED, "This secret key was removed from this node's admins.");
    assert.equal(login.keyWords(login.WAITING), login.KEY_WAITING);
    assert.equal(login.KEY_WAITING, "This secret key is waiting for another admin to approve it before it can unlock this node.");
    // Anything else is the node's own sentence, as it said it.
    for (const own of ["Too many wrong tries; wait 4 seconds.", "Wrong password", "The node refused the request (502)."]) assert.equal(login.keyWords(own), own);
    // An outcome of a sign-in, in the key's words; one that needs none has none.
    assert.deepEqual(login.keyOutcome({ answer: "refused", words: "This passkey cannot unlock the node's vault." }), { answer: "refused", words: login.KEY_WRONG });
    assert.deepEqual(login.keyOutcome({ answer: "waiting", words: login.WAITING }), { answer: "waiting", words: login.KEY_WAITING });
    // (No box reached the node: of a key that is the page's failure to seal it, not a passkey that gives no secret.)
    assert.deepEqual(login.keyOutcome({ answer: "no-prf", words: login.NO_PRF }), { answer: "refused", words: login.KEY_NOT_SEALED });
    assert.equal(login.KEY_NOT_SEALED, "This page could not seal the secret key for the node, so nothing was changed. Try again.");
    assert.deepEqual(login.keyOutcome({ answer: "unlocked" }), { answer: "unlocked" });
    assert.deepEqual(login.keyOutcome({ answer: "made" }), { answer: "made" });
    assert.equal(login.keyOutcome(undefined), undefined);
});

// ------------------------------------------------ the key's way in: what is sent, and what comes of it

const HOST = "x-admin.node.example:8080";
/** This page's own host as a browser has it (`location.hostname`: no port): what the page's proofs name. */
const PAGE_HOST = "x-admin.node.example";
const PASSWORD = "a-one-time-password";
/** A browser's `fetch` onto the stand-in node (e2e/admin-login-standin.mjs: NOT the node's code), with its cookie. `host`: the stand-in's, with its port. */
const browser = (standIn, host = HOST) => {
    const sent = [];
    const answers = [];
    let cookie = "";
    const ask = async (path, init = {}) => {
        const method = init.method ?? "GET";
        const text = typeof init.body === "string" ? init.body : "";
        sent.push({ method, path, text, body: text ? JSON.parse(text) : undefined });
        const answer = standIn.handle(method, path, { ...(method === "POST" ? { origin: `https://${host}` } : {}), ...(cookie ? { cookie } : {}) }, text);
        answers.push({ path, signedIn: cookie !== "", body: answer.body });
        if (answer.cookie !== undefined) cookie = answer.cookie.split(";")[0].endsWith("=") ? "" : answer.cookie.split(";")[0];
        return new Response(answer.status === 204 ? null : answer.body, { status: answer.status, headers: answer.contentType ? { "Content-Type": answer.contentType } : {} });
    };
    return { ask, sent, answers, signOut: () => (cookie = "") };
};
/** A node armed with the one-time password, a browser at it, and the key's way in as the page has it. */
const armed = () => {
    const standIn = adminLoginStandIn({ host: HOST, rootHost: "node.example", password: PASSWORD });
    const b = browser(standIn);
    const curve = nodeCurve();
    return { standIn, b, curve, keys: keyRoute(b.ask, curve, PAGE_HOST), client: login.adminLogin(b.ask) };
};
/** Whether any of these texts holds the key, the unlock secret, or the key's text, in a form a page would write. */
const holds = (texts, ...secrets) => texts.some((text) => secrets.some((bytes) => [hex(bytes), Buffer.from(bytes).toString("base64url"), Buffer.from(bytes).toString("base64")].some((form) => text.includes(form))) || text.includes(KEY_TEXT));

test("set-up by key: the one-time password is checked without being spent, then the key's public half and its proof are sent", async () => {
    const { standIn, b, curve, keys, client } = armed();
    // A wrong password: the node's words, and nothing is sent after the one request.
    await assert.rejects(keys.keyPassword("not the password"), (e) => e instanceof login.AdminLoginError && e.status === 403 && e.message === "Wrong password.");
    assert.deepEqual(b.sent.map((r) => r.path), ["/admin-login/key/enroll/begin"]);
    // The right one: the node says so, spends nothing, and has no admin yet.
    await keys.keyPassword(PASSWORD);
    assert.equal(b.sent.length, 2, "the password is asked about once");
    assert.deepEqual(b.sent.at(-1).body, { password: PASSWORD });
    let state = await client.state();
    assert.deepEqual([state.enrolled, state.armed, state.keyAdmin, state.signedIn], [false, true, false, false]);

    const key = await readKey(KEY_TEXT);
    const before = b.sent.length;
    assert.deepEqual(await keys.enrollKey(PASSWORD, key), { answer: "made" });
    const [begin, finish] = b.sent.slice(before);
    assert.deepEqual([begin.path, begin.body], ["/admin-login/key/enroll/begin", { password: PASSWORD }]);
    assert.equal(finish.path, "/admin-login/key/enroll/finish");
    // The challenge that was given, the public half, the proof, and the unlock secret in its box: no more.
    assert.deepEqual(Object.keys(finish.body).sort(), ["box", "challenge", "publicKey", "signature"]);
    assert.equal(fromBase64Url(finish.body.publicKey).length, 91);
    assert.equal(fromBase64Url(finish.body.signature).length, 64);
    assert.equal(fromBase64Url(finish.body.box).length, 125);
    // The node has an admin now, who is a key and is signed in; the password is spent.
    state = await client.state();
    assert.deepEqual([state.enrolled, state.armed, state.keyAdmin, state.signedIn], [true, false, true, true]);
    assert.equal(standIn.state.passkey.publicKey, finish.body.publicKey);
    assert.equal(login.screenFor(state), "admin");
    // The 32 bytes never left the page, and neither did the unlock secret in the clear; the key and the scalars made from it are wiped.
    assert.equal(holds(b.sent.map((r) => `${r.path} ${r.text}`), BYTES, Buffer.from(VECTOR_U, "hex")), false, "a request holds the key");
    assert.equal(hex(key), "00".repeat(32));
    assert.ok(curve.seen.length >= 2);
    for (const scalar of curve.seen) assert.equal(hex(scalar), "00".repeat(32));
    // A second set-up is refused: there is an admin.
    await assert.rejects(keys.enrollKey(PASSWORD, await readKey(KEY_TEXT)), (e) => e.status === 409);
});

test("sign-in by key: the proof and the box for a challenge of the node's, and the vault is unlocked by it", async () => {
    const { standIn, b, keys, client } = armed();
    await keys.enrollKey(PASSWORD, await readKey(KEY_TEXT));
    await client.signOut();
    standIn.lockVault();
    let state = await client.state();
    assert.deepEqual([state.keyAdmin, state.signedIn], [true, false]);
    assert.equal(login.screenFor(state), "sign-in");

    const key = await readKey(KEY_TEXT);
    const before = b.sent.length;
    assert.deepEqual(await keys.signInKey(key), { answer: "unlocked" });
    const [begin, finish] = b.sent.slice(before);
    assert.deepEqual([begin.path, begin.body], ["/admin-login/key/begin", {}]);
    assert.equal(finish.path, "/admin-login/key/finish");
    assert.deepEqual(Object.keys(finish.body).sort(), ["box", "challenge", "signature"]);
    assert.equal(hex(key), "00".repeat(32));
    state = await client.state();
    assert.equal(state.signedIn, true);
    assert.equal(holds(b.sent.map((r) => `${r.path} ${r.text}`), BYTES, Buffer.from(VECTOR_U, "hex")), false);
    // A proof is used once: the same finish again is refused, in the node's words.
    const again = await b.ask("/admin-login/key/finish", { method: "POST", body: finish.text });
    assert.equal(again.status, 403);
});

test("a key that is not the admin's is refused before the vault is asked, said of a key, and signs nobody in", async () => {
    const { standIn, b, keys, client } = armed();
    await keys.enrollKey(PASSWORD, await readKey(KEY_TEXT));
    await client.signOut();
    const asked = standIn.state.vaultAsked ?? 0;
    const other = await readKey("KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617");
    await assert.rejects(keys.signInKey(other), (e) => e instanceof login.AdminLoginError && e.status === 403 && e.message === login.KEY_WRONG && !e.message.includes("KwdMAj"));
    assert.equal(hex(other), "00".repeat(32));
    assert.equal(standIn.state.vaultAsked ?? 0, asked, "the vault was asked about a key that is not the admin's");
    assert.equal((await client.state()).signedIn, false);
    assert.equal(b.sent.at(-2).path, "/admin-login/key/finish");
});

test("nothing made from the key is told to a visitor who is not signed in, and the page needs none of it", async () => {
    // (Of the stand-in, which is written as the node is described; the node's own test holds the node to it.)
    const { standIn, b, keys, client } = armed();
    await keys.enrollKey(PASSWORD, await readKey(KEY_TEXT));
    await client.signOut();
    await client.state();
    await keys.signInKey(await readKey(KEY_TEXT));
    const publicKey = fromBase64Url(standIn.state.passkey.publicKey);
    const identifier = fromBase64Url(standIn.state.passkey.id);
    const toStrangers = b.answers.filter((a) => !a.signedIn).map((a) => `${a.path} ${a.body}`);
    assert.ok(toStrangers.some((text) => text.startsWith("/admin-login/key/begin ")));
    assert.ok(toStrangers.some((text) => text.startsWith("/admin-login/state ")));
    for (const text of toStrangers) for (const bytes of [publicKey, identifier]) for (const form of [hex(bytes), Buffer.from(bytes).toString("base64url"), Buffer.from(bytes).toString("base64")]) assert.equal(text.includes(form), false, text.slice(0, 60));
    // A begin's answer: the challenge, the host, the vault's challenge.
    const begun = JSON.parse(b.answers.findLast((a) => a.path === "/admin-login/key/begin").body);
    assert.deepEqual(Object.keys(begun).sort(), ["challenge", "rpId", "vault"]);
});

test("the page signs its own host and no other: an answer that names another node gets no proof, no box and no finish", async () => {
    // THE FAULT: the page signing the host the answer names. Then whatever answers this page's `begin` with ANOTHER
    // node's answer (that node's challenge, its vault's, its name) is handed a proof and a box which that node takes:
    // the key's holder, on a page that is not that node's, signs somebody else in there.
    const OTHER = "x-admin.other.example";
    const there = adminLoginStandIn({ host: `${OTHER}:8080`, rootHost: "other.example", password: PASSWORD });
    const atThere = browser(there, `${OTHER}:8080`);
    // That node's admin is this key (set up at its own admin page), and nobody is signed in to it.
    assert.deepEqual(await keyRoute(atThere.ask, nodeCurve(), OTHER).enrollKey(PASSWORD, await readKey(KEY_TEXT)), { answer: "made" });
    await login.adminLogin(atThere.ask).signOut();
    there.lockVault();
    assert.equal(there.state.sessions.size, 0);
    const asked = there.state.vaultAsked ?? 0;

    // This page is at another host. What answers it hands every request on to that node and would hand the finish on too.
    const handedOn = [];
    const curve = nodeCurve();
    const keys = keyRoute(
        async (path, init = {}) => {
            handedOn.push(path);
            return atThere.ask(path, init);
        },
        curve,
        PAGE_HOST,
    );
    const key = await readKey(KEY_TEXT);
    await assert.rejects(keys.signInKey(key), (e) => e instanceof login.AdminLoginError && e.message === login.KEY_OTHER_NODE && !e.message.includes(OTHER));
    assert.equal(login.KEY_OTHER_NODE, "This page is not the admin page of the node that answered.");
    // Nothing was signed, nothing was sent after the `begin`, and nobody is signed in there; the key is wiped.
    assert.deepEqual(handedOn, ["/admin-login/key/begin"]);
    assert.equal(curve.seen.length, 0, "the sign-in key was used for an answer that names another node");
    assert.equal(there.state.vaultAsked ?? 0, asked, "the other node's vault was handed a box");
    assert.equal(there.state.sessions.size, 0, "somebody was signed in to the other node");
    assert.equal(hex(key), "00".repeat(32));

    // THE NAME IS COMPARED AS IT IS, with this page's own: another node's, this one's in other letters, with a port,
    // with a dot after it, or its root. None is signed for; none gets a set-up, a made key's password check or a sign-in.
    for (const named of [OTHER, "X-ADMIN.NODE.EXAMPLE", HOST, `${PAGE_HOST}.`, "node.example"]) {
        const { standIn, b } = armed();
        const paths = [];
        const each = nodeCurve();
        const renamed = keyRoute(
            async (path, init = {}) => {
                paths.push(path);
                const reply = await b.ask(path, init);
                if (!path.endsWith("/begin") || !reply.ok) return reply;
                return new Response(JSON.stringify({ ...(await reply.json()), rpId: named }), { status: 200 });
            },
            each,
            PAGE_HOST,
        );
        const refused = (e) => e instanceof login.AdminLoginError && e.message === login.KEY_OTHER_NODE;
        await assert.rejects(renamed.keyPassword(PASSWORD), refused, named);
        const typed = await readKey(KEY_TEXT);
        await assert.rejects(renamed.enrollKey(PASSWORD, typed), refused, named);
        assert.deepEqual(paths, ["/admin-login/key/enroll/begin", "/admin-login/key/enroll/begin"], named);
        assert.equal(each.seen.length, 0, named);
        assert.equal(standIn.state.passkey, undefined, `an admin was set up for an answer that names ${named}`);
        assert.equal(hex(typed), "00".repeat(32));
    }
    // An answer that names no host at all is no challenge.
    const { b } = armed();
    const unnamed = keyRoute(async (path, init = {}) => {
        const reply = await b.ask(path, init);
        const { rpId: _, ...rest } = await reply.json();
        return new Response(JSON.stringify(rest), { status: 200 });
    }, nodeCurve(), PAGE_HOST);
    await assert.rejects(unnamed.enrollKey(PASSWORD, await readKey(KEY_TEXT)), /gave no challenge/);

    // A PAGE THAT DOES NOT KNOW ITS OWN HOST signs nothing and sends nothing (the host is the page's to give, and is
    // never taken from an answer).
    for (const none of [undefined, "", 7]) {
        const { b: own, curve: unused } = armed();
        const before = own.sent.length;
        await assert.rejects(keyRoute(own.ask, unused, none).enrollKey(PASSWORD, await readKey(KEY_TEXT)), /its own host/);
        assert.equal(own.sent.length, before);
        assert.equal(unused.seen.length, 0);
    }
});

test("the host a proof names is this page's own, as the browser has it", async () => {
    // What the node checks the proof against is the host the request came to, without its port. The page's own host
    // name (`location.hostname`) is that: here the node is on port 8080, and the proof it takes names no port.
    const { standIn, b, keys } = armed();
    assert.deepEqual(await keys.enrollKey(PASSWORD, await readKey(KEY_TEXT)), { answer: "made" });
    const begun = JSON.parse(b.answers.findLast((a) => a.path === "/admin-login/key/enroll/begin").body);
    assert.equal(begun.rpId, PAGE_HOST);
    assert.equal(standIn.state.passkey.key, true);
    // The gate hands the route the page's own host, and nothing else gives it one.
    const gate = readFileSync(new URL("../src/admin-login/gate.tsx", import.meta.url), "utf8");
    assert.match(gate, /const keys = keyRoute\(undefined, pageCurve, window\.location\.hostname\);/);
    const route = readFileSync(new URL("../src/lib/admin-key-route.ts", import.meta.url), "utf8").replace(/^\s*(\/\/|\*|\/\*).*$/gm, "");
    // (The answer's name is compared and never used: no proof is given a host that came from an answer.)
    assert.doesNotMatch(route, /host:\s*(b|begun|body|reply)\b/);
});

test("a test node is signed in to from a browser by a secret key, and no passkey is asked for", async () => {
    // A test node has no way in of its own. It is set up as any other node is, behind the
    // one-time password. Its vault was opened by the node's test option, so a key that is set up there unlocks
    // nothing and waits; the pages are shown all the same, because the vault is open.
    const { standIn, b, keys, client } = armed();
    standIn.state.vaultDevelopment = true;
    standIn.state.vaultWaiting = true;
    assert.equal(login.gateScreen(await client.state(), undefined), "enroll");
    assert.deepEqual(await keys.enrollKey(PASSWORD, await readKey(KEY_TEXT)), { answer: "waiting", words: login.KEY_WAITING });
    let state = await client.state();
    assert.deepEqual([state.enrolled, state.keyAdmin, state.signedIn], [true, true, true]);
    assert.deepEqual(await client.vault(), { state: "unlocked", development: true });
    assert.equal(login.gateScreen(state, await client.vault()), "admin");
    // Out, and in again by the key: two requests, both to the key's routes. (This browser has no passkeys to ask.)
    await client.signOut();
    state = await client.state();
    assert.deepEqual([state.keyAdmin, state.signedIn], [true, false]);
    assert.equal(login.gateScreen(state, await client.vault()), "sign-in");
    const before = b.sent.length;
    assert.deepEqual(await keys.signInKey(await readKey(KEY_TEXT)), { answer: "waiting", words: login.KEY_WAITING });
    assert.deepEqual(b.sent.slice(before).map((s) => s.path), ["/admin-login/key/begin", "/admin-login/key/finish"]);
    state = await client.state();
    assert.equal(state.signedIn, true);
    assert.equal(login.gateScreen(state, await client.vault()), "admin");
    // Another key is not this node's admin: refused in the key's words, and nobody is signed in.
    await client.signOut();
    const other = await readKey(await writeKey(new Uint8Array(32).fill(7)));
    await assert.rejects(keys.signInKey(other), (e) => e instanceof login.AdminLoginError && e.status === 403 && e.message === login.KEY_WRONG);
    assert.equal((await client.state()).signedIn, false);
});

test("on a test node the key admin's session changes the vault from the page: no key is asked for, no touch is sent, and what is said is the development vault's notice", async () => {
    // A test node's vault was opened by the node's test option and asks for no touch. A key that is set up there
    // waits in that vault for good (nobody approves it), so the node must not ask its session for a touch: the
    // page, which reads `development` in the vault's view, sends none.
    const { standIn, b, keys, client } = armed();
    standIn.state.vaultDevelopment = true;
    standIn.state.vaultWaiting = true;
    await keys.enrollKey(PASSWORD, await readKey(KEY_TEXT));
    const state = await client.state();
    const view = await client.vault();
    assert.deepEqual([state.keyAdmin, state.signedIn], [true, true]);

    // WHAT THE PERSON SEES: the admin pages, with the development vault's notice over them.
    assert.equal(login.gateScreen(state, view), "admin");
    assert.deepEqual(login.vaultBanner(view), { title: "Development vault", words: "Development vault secret in use." });
    // The sentence about waiting for another admin is the sign-in screen's one sentence (`lockedWords`), for a
    // visitor whose vault is NOT open. The gate draws what a sign-in was told there and nowhere else, so on a
    // test node, whose vault is open, it is not shown. (The fault: the outcome of the sign-in drawn on the pages.)
    const gate = readFileSync(new URL("../src/admin-login/gate.tsx", import.meta.url), "utf8").replace(/^\s*(\/\/|\*|\/\*).*$/gm, "");
    assert.equal([...gate.matchAll(/\boutcome\b/g)].length, 3, "what a sign-in was told is used somewhere other than the two sign-in screens");
    const signInScreens = gate.slice(gate.indexOf('if (state && screen === "sign-in")'), gate.indexOf("const notKnown"));
    assert.equal(signInScreens.split("locked={lockedWords(state, outcome)}").length - 1, 2);
    // (On a node that is not a test node the same answer is that screen's sentence, and it is true there.)
    const locked = { state: "locked", development: false };
    assert.equal(login.gateScreen(state, locked), "sign-in");
    assert.equal(login.lockedWords(state, { answer: "waiting", words: login.KEY_WAITING }), login.KEY_WAITING);

    // A CHANGE, as every page that changes the vault makes it: with what the vault's view says of `development`.
    const vault = vaultAdmin(b.ask);
    const contents = await vault.contents();
    assert.deepEqual([contents.development, contents.secrets], [true, []]);
    const typed = person();
    let before = b.sent.length;
    let after = await vault.change("set-secret", "x-signup.github", { key: typed.ask, development: contents.development, value: "typed-by-the-admin" });
    assert.deepEqual(after.secrets, ["x-signup.github"]);
    // One request: no challenge for a touch was asked for, no touch was sent, and nobody was asked for the key.
    assert.deepEqual(b.sent.slice(before).map((r) => [r.method, r.path]), [["POST", "/vault/set-secret"]]);
    assert.deepEqual(b.sent.at(-1).body, { label: "x-signup.github", value: "typed-by-the-admin" });
    assert.equal(typed.given.length, 0, "the key was asked for on a test node");
    // Read back, and taken away the same way.
    assert.deepEqual((await vault.contents()).secrets, ["x-signup.github"]);
    before = b.sent.length;
    after = await vault.change("remove-secret", "x-signup.github", { key: typed.ask, development: contents.development });
    assert.deepEqual(after.secrets, []);
    assert.deepEqual(b.sent.slice(before).map((r) => [r.method, r.path, r.body]), [["POST", "/vault/remove-secret", { label: "x-signup.github" }]]);
    assert.equal(typed.given.length, 0);

    // ONLY AN ADMIN: signed out, the same change is refused and nothing is set.
    await client.signOut();
    await assert.rejects(vault.change("set-secret", "x-signup.github", { key: typed.ask, development: true, value: "v" }), (e) => e instanceof login.AdminLoginError && e.status === 401);
    assert.equal(standIn.state.vaultSecrets.size, 0);
    // ON A NODE THAT IS NOT A TEST NODE the session alone changes nothing: a change without a touch is refused.
    const real = armed();
    await real.keys.enrollKey(PASSWORD, await readKey(KEY_TEXT));
    assert.deepEqual(await real.client.vault(), { state: "unlocked", development: false });
    await assert.rejects(vaultAdmin(real.b.ask).change("set-secret", "x-signup.github", { key: typed.ask, development: true, value: "v" }), (e) => e.status === 400 && /"touch"/.test(e.message));
    assert.equal(real.standIn.state.vaultSecrets.size, 0);
});

test("a node whose admin is a passkey, or that has none, refuses a key in words; a node that gives no vault challenge is set up without a box", async () => {
    const { standIn, keys } = armed();
    await assert.rejects(keys.signInKey(await readKey(KEY_TEXT)), (e) => e.status === 409 && e.message === "This node has no admin yet");
    standIn.state.passkey = { id: "AAAA", publicKey: "AAAA" };
    const key = await readKey(KEY_TEXT);
    await assert.rejects(keys.signInKey(key), (e) => e.status === 409 && e.message === "This node's admin signs in with a passkey");
    assert.equal(hex(key), "00".repeat(32));
    // A set-up by key there, with the right password, is told the same; on a node whose admin is a key, that it is set up.
    await assert.rejects(keys.enrollKey(PASSWORD, await readKey(KEY_TEXT)), (e) => e.status === 409 && e.message === "This node's admin signs in with a passkey");
    const taken = armed();
    await taken.keys.enrollKey(PASSWORD, await readKey(KEY_TEXT));
    await assert.rejects(taken.keys.enrollKey(PASSWORD, await readKey(KEY_TEXT)), (e) => e.status === 409 && e.message === "This node's admin is already set up");
    // ... and a passkey's enrolment there is told what the admin is.
    const passkeys = await taken.b.ask("/admin-login/enroll/begin", { method: "POST", body: JSON.stringify({ password: PASSWORD }) });
    assert.equal(passkeys.status, 409);
    assert.equal((await passkeys.json()).error, "This node's admin signs in with a secret key");
    // What is not a key's 32 bytes is not sent for: said, and the node is asked nothing.
    const fresh = armed();
    for (const not of [new Uint8Array(31), new Uint8Array(33), KEY_TEXT, undefined]) {
        await assert.rejects(fresh.keys.signInKey(not), /The secret key was not read: nothing was sent\./);
        await assert.rejects(fresh.keys.enrollKey(PASSWORD, not), /The secret key was not read: nothing was sent\./);
    }
    assert.equal(fresh.b.sent.length, 0);
    // No vault to make a box for (a node without one): the set-up stands, and says nothing of a vault.
    const bare = armed();
    bare.standIn.state.vaultSilent = true;
    assert.equal(await bare.keys.enrollKey(PASSWORD, await readKey(KEY_TEXT)), undefined);
    assert.deepEqual(Object.keys(bare.b.sent.at(-1).body).sort(), ["challenge", "publicKey", "signature"]);
    assert.equal((await bare.client.state()).keyAdmin, true);
});
