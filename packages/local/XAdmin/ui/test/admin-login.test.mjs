// The admin sign-in's client code (src/lib/admin-login.ts) against a
// stand-in for the node's routes (e2e/admin-login-standin.mjs: NOT the
// node's code) and a passkey device made here with node's own P-256.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import crypto from "node:crypto";
import test from "node:test";

import { adminLoginStandIn } from "../e2e/admin-login-standin.mjs";
import {
    AdminLoginError,
    CANNOT_ENROLL,
    adminLogin,
    canEnroll,
    creationOptions,
    enrollFinishBody,
    fromBase64Url,
    parseEnrollBegin,
    parseSignInBegin,
    parseState,
    requestOptions,
    screenFor,
    signInFinishBody,
    toBase64Url,
    wasCancelled,
} from "../src/lib/admin-login.ts";

const HOST = "x-admin.node.example:8080";
const ORIGIN = `https://${HOST}`;
const PASSWORD = "a-one-time-password";

const buffer = (b) => b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength);

/** A browser's `fetch` for the stand-in: this page's origin on every POST, and a cookie jar. */
const browser = (node, origin = ORIGIN) => {
    const sent = [];
    let cookie = "";
    const ask = async (path, init = {}) => {
        const method = init.method ?? "GET";
        const text = typeof init.body === "string" ? init.body : "";
        sent.push({ method, path, body: text ? JSON.parse(text) : undefined, init });
        const answer = node.handle(method, path, { ...(method === "POST" ? { origin } : {}), ...(cookie ? { cookie } : {}) }, text);
        if (answer.cookie !== undefined) cookie = answer.cookie.split(";")[0].endsWith("=") ? "" : answer.cookie.split(";")[0];
        return new Response(answer.status === 204 ? null : answer.body, { status: answer.status, headers: answer.contentType ? { "Content-Type": answer.contentType } : {} });
    };
    return { ask, sent, cookie: () => cookie };
};

/** A passkey device: P-256, user verified, as a browser hands its answers to a page. */
const device = (origin = ORIGIN) => {
    const made = [];
    const seen = {};
    const clientData = (type, challenge) => new TextEncoder().encode(JSON.stringify({ type, challenge: toBase64Url(challenge), origin, crossOrigin: false }));
    const authData = (rpId) => new Uint8Array([...crypto.createHash("sha256").update(rpId).digest(), 0x05, 0, 0, 0, 1]);
    return {
        made,
        seen,
        create: async ({ publicKey }) => {
            seen.create = publicKey;
            const pair = crypto.generateKeyPairSync("ec", { namedCurve: "prime256v1" });
            const id = new Uint8Array(crypto.randomBytes(16));
            const spki = new Uint8Array(pair.publicKey.export({ format: "der", type: "spki" }));
            made.push({ id, key: pair.privateKey, spki });
            return {
                rawId: buffer(id),
                response: {
                    clientDataJSON: buffer(clientData("webauthn.create", publicKey.challenge)),
                    getAuthenticatorData: () => buffer(authData(publicKey.rp.id)),
                    getPublicKey: () => buffer(spki),
                    getPublicKeyAlgorithm: () => -7,
                },
            };
        },
        get: async ({ publicKey }) => {
            seen.get = publicKey;
            const allowed = (publicKey.allowCredentials ??[]).map((c) => toBase64Url(c.id));
            const held = made.find((k) => allowed.includes(toBase64Url(k.id)));
            if (!held) throw Object.assign(new Error("no passkey"), { name: "NotAllowedError" });
            const client = clientData("webauthn.get", publicKey.challenge);
            const auth = authData(publicKey.rpId);
            const signature = crypto.sign("sha256", Buffer.concat([auth, crypto.createHash("sha256").update(client).digest()]), held.key);
            return { rawId: buffer(held.id), response: { clientDataJSON: buffer(client), authenticatorData: buffer(auth), signature: buffer(new Uint8Array(signature)) } };
        },
    };
};

const B64URL = /^[A-Za-z0-9_-]+$/;

test("base64url without padding, both ways", () => {
    for (const n of[0, 1, 2, 3, 4, 5, 31, 32, 33, 65]) {
        const bytes = new Uint8Array(crypto.randomBytes(n));
        const text = toBase64Url(bytes);
        assert.equal(text, Buffer.from(bytes).toString("base64url"));
        assert.deepEqual([...fromBase64Url(text)],[...bytes]);
    }
    assert.equal(toBase64Url(new Uint8Array([0xfb, 0xff, 0xfe])), "-__-");
    assert.equal(toBase64Url(new Uint8Array([1, 2, 3, 4]).buffer), "AQIDBA");
    // A view's own bytes, not its buffer's.
    assert.equal(toBase64Url(new Uint8Array([9, 1, 2, 3, 4, 9]).subarray(1, 5)), "AQIDBA");
    for (const bad of["AQIDBA==", "AQ+D", "AQ/D", "A", "AQ ID"]) assert.throws(() => fromBase64Url(bad), /base64url/);
});

test("the state: what is shown for each", () => {
    const state = (o) => parseState({ enrolled: false, armed: false, signedIn: false, authorized: false, rpId: "x-admin.node.example", rootHost: "node.example", ...o });
    assert.equal(screenFor(undefined), "open");
    assert.equal(screenFor(state({ armed: true })), "enroll");
    assert.equal(screenFor(state({})), "not-armed");
    assert.equal(screenFor(state({ enrolled: true })), "sign-in");
    assert.equal(screenFor(state({ enrolled: true, signedIn: true, authorized: true })), "admin");
    // An admin by other means (loopback, an appointed account) is shown the admin pages only on a node with no
    // passkey and none to be enrolled; where there is one, or enrolment is armed, the passkey's screen and nothing else.
    assert.equal(screenFor(state({ authorized: true })), "admin");
    assert.equal(screenFor(state({ authorized: true, armed: true })), "enroll");
    assert.equal(screenFor(state({ authorized: true, enrolled: true })), "sign-in");
    assert.equal(screenFor(state({ authorized: true, enrolled: true, signedIn: true })), "admin");
    // A node that does not say `authorized` yet: the passkey's session is the way in.
    assert.equal(parseState({ enrolled: true, armed: false, signedIn: true, rpId: "x" })?.authorized, true);
    assert.equal(parseState({ enrolled: true, armed: false, signedIn: false, rpId: "x" })?.authorized, false);
    assert.equal(parseState({ enrolled: true, armed: false, signedIn: false })?.rootHost, "");
    // Not the state: an older node's answer to an address it does not know.
    for (const not of[undefined, null, "<!doctype html>",[], {}, { enrolled: "yes", armed: false, signedIn: false }]) assert.equal(parseState(not), undefined);
});

test("the options a browser is given", () => {
    const begin = parseEnrollBegin({ challenge: "AQID", rpId: "x-admin.node.example", rpName: "node.example node admin", user: { id: "YWRtaW4", name: "admin" }, pubKeyCredParams:[{ type: "public-key", alg: -7 }], timeout: 300000 });
    const create = creationOptions(begin);
    assert.deepEqual([...(create.challenge)],[1, 2, 3]);
    assert.deepEqual(create.rp, { id: "x-admin.node.example", name: "node.example node admin" });
    assert.equal(new TextDecoder().decode(create.user.id), "admin");
    assert.equal(create.user.name, "admin");
    assert.equal(create.user.displayName, "admin");
    assert.deepEqual(create.pubKeyCredParams,[{ type: "public-key", alg: -7 }]);
    assert.equal(create.attestation, "none");
    assert.deepEqual(create.authenticatorSelection, { residentKey: "preferred", userVerification: "required" });
    assert.equal(create.timeout, 300000);

    const get = requestOptions(parseSignInBegin({ challenge: "BAUG", rpId: "x-admin.node.example", credentialIds:["AQIDBA"], timeout: 120000 }));
    assert.deepEqual([...(get.challenge)],[4, 5, 6]);
    assert.equal(get.rpId, "x-admin.node.example");
    assert.equal(get.userVerification, "required");
    assert.equal(get.timeout, 120000);
    assert.equal(get.allowCredentials?.length, 1);
    assert.equal(get.allowCredentials?.[0].type, "public-key");
    assert.deepEqual([...(get.allowCredentials?.[0].id)],[1, 2, 3, 4]);

    for (const bad of[null, {}, { challenge: "AQID", rpId: "x" }, { challenge: "", rpId: "x", user: { id: "a", name: "a" }, pubKeyCredParams:[{ type: "public-key", alg: -7 }] }]) assert.throws(() => parseEnrollBegin(bad), /not one this page understands/);
    for (const bad of[null, {}, { challenge: "AQID", rpId: "x" }, { challenge: "AQID", rpId: "x", credentialIds:[1] }]) assert.throws(() => parseSignInBegin(bad), /not one this page understands/);
});

test("what the node is sent back", () => {
    const made = { rawId: new Uint8Array([1, 2, 3, 4]).buffer, response: { clientDataJSON: new Uint8Array([5]).buffer, getAuthenticatorData: () => new Uint8Array([6, 7]).buffer, getPublicKey: () => new Uint8Array([8, 9, 10]).buffer, getPublicKeyAlgorithm: () => -7 } };
    assert.deepEqual(enrollFinishBody("the-challenge", made), { challenge: "the-challenge", credentialId: "AQIDBA", clientDataJSON: "BQ", authenticatorData: "Bgc", publicKey: "CAkK", algorithm: -7 });
    const used = { rawId: new Uint8Array([1, 2, 3, 4]).buffer, response: { clientDataJSON: new Uint8Array([5]).buffer, authenticatorData: new Uint8Array([6, 7]).buffer, signature: new Uint8Array([0x30, 0x06]).buffer } };
    assert.deepEqual(signInFinishBody("another", used), { challenge: "another", credentialId: "AQIDBA", clientDataJSON: "BQ", authenticatorData: "Bgc", signature: "MAY" });
});

test("a browser without the accessors cannot enrol, and is told so", () => {
    class Full {
        getAuthenticatorData() {}
        getPublicKey() {}
        getPublicKeyAlgorithm() {}
    }
    class Old {
        getAuthenticatorData() {}
    }
    assert.equal(canEnroll({ PublicKeyCredential: class {}, AuthenticatorAttestationResponse: Full }), true);
    assert.equal(canEnroll({ PublicKeyCredential: class {}, AuthenticatorAttestationResponse: Old }), false);
    assert.equal(canEnroll({ AuthenticatorAttestationResponse: Full }), false);
    assert.equal(canEnroll({}), false);
    const old = { rawId: new ArrayBuffer(4), response: { clientDataJSON: new ArrayBuffer(1) } };
    assert.throws(() => enrollFinishBody("c", old), (e) => e.message === CANNOT_ENROLL);
    const noKey = { rawId: new ArrayBuffer(4), response: { clientDataJSON: new ArrayBuffer(1), getAuthenticatorData: () => new ArrayBuffer(37), getPublicKey: () => null, getPublicKeyAlgorithm: () => -8 } };
    assert.throws(() => enrollFinishBody("c", noKey), /no public key/);
});

test("a node without the routes: the pages are shown as before", async () => {
    assert.equal(await adminLogin(async () => new Response("Not found", { status: 404 })).state(), undefined);
    assert.equal(await adminLogin(async () => new Response("<!doctype html><title>admin</title>", { status: 200 })).state(), undefined);
    await assert.rejects(adminLogin(async () => new Response("no", { status: 500 })).state(), (e) => e.status === 500);
});

test("armed, enrolled, signed in, out, and in again", async () => {
    const node = adminLoginStandIn({ host: HOST, rootHost: "node.example", password: PASSWORD });
    const b = browser(node);
    const keys = device();
    const client = adminLogin(b.ask);

    let state = await client.state();
    assert.deepEqual(state, { enrolled: false, armed: true, signedIn: false, authorized: false, rpId: "x-admin.node.example", rootHost: "node.example" });
    assert.equal(screenFor(state), "enroll");
    // Asked of this page's own host, with its cookies, and never from a cache.
    assert.equal(b.sent[0].path, "/admin-login/state");
    assert.equal(b.sent[0].init.credentials, "same-origin");
    assert.equal(b.sent[0].init.cache, "no-store");

    await client.enroll(PASSWORD, keys);
    const[begin, finish] = b.sent.slice(1);
    assert.deepEqual([begin.method, begin.path, begin.body],["POST", "/admin-login/enroll/begin", { password: PASSWORD }]);
    assert.equal(begin.init.credentials, "same-origin");
    assert.equal((begin.init.headers)["Content-Type"], "application/json");
    assert.equal(finish.path, "/admin-login/enroll/finish");
    assert.deepEqual(Object.keys(finish.body).sort(),["algorithm", "authenticatorData", "challenge", "clientDataJSON", "credentialId", "publicKey"]);
    for (const name of["challenge", "credentialId", "clientDataJSON", "authenticatorData", "publicKey"]) assert.match(finish.body[name], B64URL, name);
    assert.equal(finish.body.algorithm, -7);
    // The challenge the node gave is the one the passkey was asked with, and the one sent back.
    assert.equal(finish.body.challenge, toBase64Url(keys.seen.create.challenge));
    assert.equal(finish.body.credentialId, toBase64Url(keys.made[0].id));
    assert.equal(finish.body.publicKey, toBase64Url(keys.made[0].spki));
    assert.equal(keys.seen.create.attestation, "none");
    assert.equal(keys.seen.create.rp.id, "x-admin.node.example");
    assert.equal(keys.seen.create.rp.name, "node.example node admin");
    assert.match(b.cookie(), /^__Host-ADMIN=.+/);

    state = await client.state();
    assert.deepEqual([state?.enrolled, state?.armed, state?.signedIn, state?.authorized],[true, false, true, true]);
    assert.equal(screenFor(state), "admin");

    await client.signOut();
    assert.deepEqual([b.sent.at(-1).method, b.sent.at(-1).path],["POST", "/admin-login/out"]);
    assert.equal(b.cookie(), "");
    state = await client.state();
    assert.deepEqual([state?.enrolled, state?.signedIn, state?.authorized],[true, false, false]);
    assert.equal(screenFor(state), "sign-in");

    const before = b.sent.length;
    await client.signIn(keys);
    const[begin2, finish2] = b.sent.slice(before);
    assert.deepEqual([begin2.method, begin2.path, begin2.body],["POST", "/admin-login/begin", {}]);
    assert.equal(finish2.path, "/admin-login/finish");
    assert.deepEqual(Object.keys(finish2.body).sort(),["authenticatorData", "challenge", "clientDataJSON", "credentialId", "signature"]);
    for (const name of Object.keys(finish2.body)) assert.match(finish2.body[name], B64URL, name);
    assert.equal(finish2.body.challenge, toBase64Url(keys.seen.get.challenge));
    assert.equal(keys.seen.get.userVerification, "required");
    assert.deepEqual(keys.seen.get.allowCredentials.map((c) => toBase64Url(c.id)),[toBase64Url(keys.made[0].id)]);
    assert.equal(screenFor(await client.state()), "admin");

    // The password is spent: nothing enrols again, and the node's words are the error's.
    await assert.rejects(client.enroll(PASSWORD, device()), (e) => e.status === 409 && e.message === "A passkey is already enrolled for this node's admin.");
});

test("an admin by other means is shown the passkey's screens all the same, until signed in by it", async () => {
    const node = adminLoginStandIn({ host: HOST, rootHost: "node.example", password: PASSWORD });
    node.state.authorizedOtherwise = true;
    const b = browser(node);
    const client = adminLogin(b.ask);
    let state = await client.state();
    assert.deepEqual([state?.enrolled, state?.armed, state?.signedIn, state?.authorized],[false, true, false, true]);
    assert.equal(screenFor(state), "enroll");
    const keys = device();
    await client.enroll(PASSWORD, keys);
    await client.signOut();
    state = await client.state();
    assert.deepEqual([state?.enrolled, state?.signedIn, state?.authorized],[true, false, true]);
    assert.equal(screenFor(state), "sign-in");
    await client.signIn(keys);
    state = await client.state();
    assert.equal(state?.signedIn, true);
    assert.equal(screenFor(state), "admin");
    // And a node with no passkey and none to be enrolled: its admin by other means has the admin pages.
    const bare = adminLoginStandIn({ host: HOST, rootHost: "node.example" });
    bare.state.authorizedOtherwise = true;
    assert.equal(screenFor(await adminLogin(browser(bare).ask).state()), "admin");
    bare.state.authorizedOtherwise = false;
    assert.equal(screenFor(await adminLogin(browser(bare).ask).state()), "not-armed");
});

test("what the node refuses is said in the node's words", async () => {
    const node = adminLoginStandIn({ host: HOST, rootHost: "node.example", password: PASSWORD });
    const client = adminLogin(browser(node).ask);
    const keys = device();
    await assert.rejects(client.enroll("not-the-password!", keys), (e) => e instanceof AdminLoginError && e.status === 403 && e.message === "Wrong password.");
    assert.equal(keys.made.length, 0, "a passkey was asked for with a wrong password");

    // A prompt that was closed: nothing is enrolled, the password is not spent, and the same one enrols.
    const closed = { create: async () => Promise.reject(Object.assign(new Error("The operation was not allowed."), { name: "NotAllowedError" })), get: async () => null };
    await assert.rejects(client.enroll(PASSWORD, closed), wasCancelled);
    assert.equal((await client.state())?.armed, true);

    // A passkey made for another origin: 400, nothing stored.
    await assert.rejects(client.enroll(PASSWORD, device("https://evil.example")), (e) => e.status === 400 && /clientDataJSON is from https:\/\/evil\.example/.test(e.message));
    assert.equal((await client.state())?.enrolled, false);
    await client.enroll(PASSWORD, keys);
    await client.signOut();

    // Another device's signature for the enrolled passkey's id.
    const other = device();
    await other.create({ publicKey: keys.seen.create });
    other.made[0].id = keys.made[0].id;
    await assert.rejects(client.signIn(other), (e) => e.status === 403 && /signature/.test(e.message));
    assert.equal((await client.state())?.signedIn, false);

    // A page of another origin is refused by the stand-in, as the node refuses it.
    await assert.rejects(adminLogin(browser(node, "https://evil.example").ask).signIn(keys), (e) => e.status === 403);

    // Five wrong passwords disarm; and no password, or a short one, never arms.
    const second = adminLoginStandIn({ host: HOST, rootHost: "node.example", password: PASSWORD });
    const guesser = adminLogin(browser(second).ask);
    for (let i = 0; i < 5; ++i) await assert.rejects(guesser.enroll(`wrong-password-no-${i}`, keys), (e) => e.status === 403);
    assert.equal(screenFor(await guesser.state()), "not-armed");
    await assert.rejects(guesser.enroll(PASSWORD, keys), (e) => e.status === 409);
    assert.equal(screenFor(await adminLogin(browser(adminLoginStandIn({ host: HOST, rootHost: "node.example" })).ask).state()), "not-armed");
    assert.equal(screenFor(await adminLogin(browser(adminLoginStandIn({ host: HOST, rootHost: "node.example", password: "short" })).ask).state()), "not-armed");
});
