// The admin sign-in's client code (src/lib/admin-login.ts) against a
// stand-in for the node's routes (e2e/admin-login-standin.mjs: NOT the
// node's code) and a passkey device made here with node's own P-256.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import crypto from "node:crypto";
import test from "node:test";

import { VAULT_REFUSAL, adminLoginStandIn } from "../e2e/admin-login-standin.mjs";
import {
    AdminLoginError,
    CANNOT_ENROLL,
    DEVELOPMENT_VAULT,
    LOCKED,
    NOT_ASKED,
    NOT_SEALED,
    NO_PRF,
    TOUCH_AGAIN,
    WAITING,
    adminLogin,
    boxFor,
    canEnroll,
    creationOptions,
    enrollFinishBody,
    fromBase64Url,
    gateScreen,
    lockedWords,
    parseEnrollBegin,
    parseSignInBegin,
    parseState,
    parseVaultView,
    prfOf,
    requestOptions,
    screenFor,
    signInFinishBody,
    toBase64Url,
    vaultBanner,
    vaultIsLocked,
    vaultIsOpen,
    vaultOutcome,
    wasCancelled,
} from "../src/lib/admin-login.ts";
import { PRF_INPUT, unlockSecret } from "../src/lib/vault-box.ts";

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
const device = (origin = ORIGIN, { prf, prfAtCreate } = {}) => {
    const made = [];
    /** `prompts`: how often the person was asked for the passkey. */
    const seen = { prompts: 0 };
    /** The PRF extension, if this device has it (`prf`: its own secret): HMAC-SHA256 of what it is asked to evaluate. */
    const prfResults = (publicKey) => {
        const first = publicKey.extensions?.prf?.eval?.first;
        if (!prf || !first) return {};
        const out = crypto.createHmac("sha256", prf).update(first).digest();
        seen.prf = new Uint8Array(out);
        return { prf: { results: { first: buffer(new Uint8Array(out)) } } };
    };
    const clientData = (type, challenge) => new TextEncoder().encode(JSON.stringify({ type, challenge: toBase64Url(challenge), origin, crossOrigin: false }));
    const authData = (rpId) => new Uint8Array([...crypto.createHash("sha256").update(rpId).digest(), 0x05, 0, 0, 0, 1]);
    return {
        made,
        seen,
        create: async ({ publicKey }) => {
            seen.prompts += 1;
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
                // (An authenticator that evaluates PRF only at a sign-in says nothing of results here.)
                getClientExtensionResults: () => (prfAtCreate ? prfResults(publicKey) : prf ? { prf: { enabled: true } } : {}),
            };
        },
        get: async ({ publicKey }) => {
            seen.prompts += 1;
            seen.get = publicKey;
            const allowed = (publicKey.allowCredentials ??[]).map((c) => toBase64Url(c.id));
            const held = made.find((k) => allowed.includes(toBase64Url(k.id)));
            if (!held) throw Object.assign(new Error("no passkey"), { name: "NotAllowedError" });
            const client = clientData("webauthn.get", publicKey.challenge);
            const auth = authData(publicKey.rpId);
            const signature = crypto.sign("sha256", Buffer.concat([auth, crypto.createHash("sha256").update(client).digest()]), held.key);
            const results = prfResults(publicKey);
            return { rawId: buffer(held.id), response: { clientDataJSON: buffer(client), authenticatorData: buffer(auth), signature: buffer(new Uint8Array(signature)) }, getClientExtensionResults: () => results };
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
    assert.equal(screenFor(state({ devPassword: false, armed: true })), "enroll");
    assert.equal(screenFor(state({ devPassword: "true" })), "not-armed");
    assert.equal(screenFor(state({ devPassword: true, enrolled: true })), "sign-in");
    assert.equal(screenFor(state({ devPassword: true, armed: true, authorized: true })), "dev-password");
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

test("a test node signs in by development password without a passkey", async () => {
    const b = browser({
        handle(method, path, { cookie }, text) {
            if (path === "/admin-login/state")
                return { status: 200, body: JSON.stringify({ enrolled: false, armed: false, devPassword: true, signedIn: cookie === "session=test" }) };
            assert.equal(method, "POST");
            assert.equal(path, "/admin-login/dev-password");
            if (JSON.parse(text).password !== " test password ")
                return { status: 403, body: JSON.stringify({ error: "Wrong password." }) };
            return { status: 200, body: "{}", cookie: "session=test; HttpOnly" };
        },
    });
    const client = adminLogin(b.ask);
    assert.equal(gateScreen(await client.state(), undefined), "dev-password");
    await assert.rejects(client.devPassword("wrong"), (e) => e instanceof AdminLoginError && e.status === 403 && e.message === "Wrong password.");
    await client.devPassword(" test password ");
    const { body, init } = b.sent.at(-1);
    assert.deepEqual(body, { password: " test password " });
    assert.equal(init.headers["Content-Type"], "application/json");
    assert.equal(init.credentials, "same-origin");
    assert.equal(init.cache, "no-store");
    const state = await client.state();
    assert.equal(state.signedIn, true);
    assert.equal(gateScreen(state, "absent"), "admin");
    assert.equal(gateScreen(state, { state: "locked", development: false }), "dev-password");
});

test("armed, enrolled, signed in, out, and in again", async () => {
    const node = adminLoginStandIn({ host: HOST, rootHost: "node.example", password: PASSWORD });
    const b = browser(node);
    const keys = device();
    const client = adminLogin(b.ask);

    let state = await client.state();
    assert.deepEqual(state, { enrolled: false, armed: true, devPassword: false, keyAdmin: false, signedIn: false, authorized: false, rpId: "x-admin.node.example", rootHost: "node.example" });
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

// ------------------------------------------------------------ the node's vault

const hex = (bytes) => Buffer.from(bytes).toString("hex");

/** Whether anything the page sent holds these bytes, in any form a page would write them. */
const sentAnywhere = (sent, bytes) => {
    const all = JSON.stringify(sent.map((r) => r.body));
    return [hex(bytes), Buffer.from(bytes).toString("base64url"), Buffer.from(bytes).toString("base64")].some((form) => all.includes(form));
};

test("a sign-in asks the passkey for its secret for the node's vault", () => {
    const get = requestOptions(parseSignInBegin({ challenge: "BAUG", rpId: "x-admin.node.example", credentialIds:["AQIDBA"], timeout: 120000, vault: { publicKey: "BA", nonce: "AQ" } }));
    assert.deepEqual(Object.keys(get.extensions),["prf"]);
    assert.deepEqual(Object.keys(get.extensions.prf),["eval"]);
    assert.deepEqual(Object.keys(get.extensions.prf.eval),["first"]);
    assert.equal(get.extensions.prf.eval.first, PRF_INPUT);
    assert.equal(new TextDecoder().decode(get.extensions.prf.eval.first), "psibase node vault v1");
    // Asked whether or not the node gave a challenge, and at every sign-in.
    assert.equal(requestOptions(parseSignInBegin({ challenge: "BAUG", rpId: "x", credentialIds:[] })).extensions.prf.eval.first, PRF_INPUT);
    // A new passkey is asked for it at its making already (one touch where the authenticator answers there).
    const create = creationOptions(parseEnrollBegin({ challenge: "AQID", rpId: "x", user: { id: "YQ", name: "admin" }, pubKeyCredParams:[{ type: "public-key", alg: -7 }] }));
    assert.deepEqual(Object.keys(create.extensions.prf),["eval"]);
    assert.equal(create.extensions.prf.eval.first, PRF_INPUT);
    assert.deepEqual(parseEnrollBegin({ challenge: "AQID", rpId: "x", user: { id: "YQ", name: "admin" }, pubKeyCredParams:[{ type: "public-key", alg: -7 }], vault: { publicKey: "BA", nonce: "AQ" } }).vault, { publicKey: "BA", nonce: "AQ" });

    // The vault's challenge is read from the answer to `begin`, or is not there.
    assert.deepEqual(parseSignInBegin({ challenge: "BAUG", rpId: "x", credentialIds:[], vault: { publicKey: "BA", nonce: "AQ" } }).vault, { publicKey: "BA", nonce: "AQ" });
    for (const none of[undefined, null, {}, { publicKey: "BA" }, { publicKey: 1, nonce: "AQ" }, "BA"]) assert.equal(parseSignInBegin({ challenge: "BAUG", rpId: "x", credentialIds:[], vault: none }).vault, undefined);
});

test("the passkey's secret at this sign-in, or none", () => {
    const used = (results) => ({ rawId: new ArrayBuffer(4), response: {}, getClientExtensionResults: () => results });
    const secret = new Uint8Array(32).fill(7);
    assert.deepEqual(prfOf(used({ prf: { results: { first: secret.buffer } } })), secret);
    assert.deepEqual(prfOf(used({ prf: { results: { first: secret } } })), secret);
    // A view's own bytes, and a copy: wiping it does not reach into the browser's.
    const copy = prfOf(used({ prf: { results: { first: new Uint8Array([9, ...secret, 9]).subarray(1, 33) } } }));
    assert.deepEqual(copy, secret);
    // What a passkey said when it was made (`enabled`) is not an answer; nor is a wrong length.
    for (const none of[{}, { prf: {} }, { prf: { enabled: true } }, { prf: { results: {} } }, { prf: { results: { first: new Uint8Array(31).buffer } } }]) assert.equal(prfOf(used(none)), undefined);
    assert.equal(prfOf({ rawId: new ArrayBuffer(4), response: {} }), undefined);

    assert.deepEqual(signInFinishBody("c", { rawId: new Uint8Array([1]).buffer, response: { clientDataJSON: new Uint8Array([5]).buffer, authenticatorData: new Uint8Array([6]).buffer, signature: new Uint8Array([7]).buffer } }, new Uint8Array([1, 2, 3, 4])), { challenge: "c", credentialId: "AQ", clientDataJSON: "BQ", authenticatorData: "Bg", signature: "Bw", box: "AQIDBA" });
});

test("what the vault said, in words for the admin", () => {
    assert.deepEqual(vaultOutcome({ signedIn: true, vault: "made" }), { answer: "made" });
    assert.deepEqual(vaultOutcome({ signedIn: true, vault: "unlocked" }), { answer: "unlocked" });
    assert.deepEqual(vaultOutcome({ signedIn: true, vault: "waiting" }), { answer: "waiting", words: WAITING });
    assert.deepEqual(vaultOutcome({ signedIn: true, vault: "no-prf" }), { answer: "no-prf", words: NO_PRF });
    // The vault's refusal, in its own words.
    assert.deepEqual(vaultOutcome({ signedIn: true, vault: VAULT_REFUSAL }), { answer: "refused", words: "This passkey cannot unlock the node's vault." });
    assert.deepEqual(vaultOutcome({ vault: "too many wrong tries; wait 4 seconds" }), { answer: "refused", words: "Too many wrong tries; wait 4 seconds." });
    // A node that says nothing of a vault.
    for (const none of[undefined, null, {}, { signedIn: true }, { vault: "" }, { vault: 1 }]) assert.equal(vaultOutcome(none), undefined);
    assert.equal(vaultIsLocked(undefined), false);
    assert.equal(vaultIsLocked({ answer: "made" }), false);
    assert.equal(vaultIsLocked({ answer: "unlocked" }), false);
    for (const answer of["waiting", "no-prf", "refused", "not-asked"]) assert.equal(vaultIsLocked({ answer }), true);
});

test("the box is made and the secrets are wiped, whatever happens", async () => {
    const node = crypto.createECDH("prime256v1");
    node.generateKeys();
    const challenge = { publicKey: toBase64Url(node.getPublicKey()), nonce: toBase64Url(crypto.randomBytes(32)) };
    const prf = new Uint8Array(32).fill(3);
    const { box, failed } = await boxFor(prf, challenge);
    assert.equal(failed, undefined);
    assert.equal(box.length, 125);
    assert.deepEqual([...prf], new Array(32).fill(0), "the passkey's answer was not wiped");
    // No secret, or no challenge: no box, and the secret is wiped all the same.
    assert.deepEqual(await boxFor(undefined, challenge), {});
    const unused = new Uint8Array(32).fill(3);
    assert.deepEqual(await boxFor(unused, undefined), {});
    assert.deepEqual([...unused], new Array(32).fill(0));
    // A challenge that is not one: said as a failure, with nothing of the secret in it.
    for (const bad of[{ publicKey: "BAUG", nonce: challenge.nonce }, { publicKey: challenge.publicKey, nonce: "AQ" }, { publicKey: "not base64url!", nonce: challenge.nonce }]) {
        const again = new Uint8Array(32).fill(3);
        assert.deepEqual(await boxFor(again, bad), { failed: true });
        assert.deepEqual([...again], new Array(32).fill(0));
    }
});

test("the sign-in unlocks the node's vault: made, unlocked, and what is sent", async () => {
    const node = adminLoginStandIn({ host: HOST, rootHost: "node.example", password: PASSWORD });
    const b = browser(node);
    const keys = device(ORIGIN, { prf: crypto.randomBytes(32) });
    const client = adminLogin(b.ask);

    // Enrolment with a passkey that gives its secret only at a sign-in: made, then used once more as its first
    // sign-in. Two prompts, and the screen is told before the second. (Fault: a second prompt nobody explained.)
    const told = [];
    const enrolled = await client.enroll(PASSWORD, keys, () => told.push(keys.seen.prompts));
    assert.deepEqual(enrolled, { answer: "made" });
    assert.deepEqual(b.sent.map((r) => r.path),["/admin-login/enroll/begin", "/admin-login/enroll/finish", "/admin-login/begin", "/admin-login/finish"]);
    assert.equal(keys.seen.prompts, 2);
    assert.deepEqual(told,[1], "the second touch was not announced before its prompt, once");
    assert.equal(TOUCH_AGAIN, "Touch once more: this passkey gives the node's unlock secret only on sign-in.");
    assert.equal(keys.seen.create.extensions.prf.eval.first, PRF_INPUT);
    assert.equal(keys.seen.get.extensions.prf.eval.first, PRF_INPUT);
    // The enrolment's finish carries no box: an enrolment unlocks nothing.
    assert.equal("box" in b.sent[1].body, false);
    const finish = b.sent[3].body;
    assert.deepEqual(Object.keys(finish).sort(),["authenticatorData", "box", "challenge", "clientDataJSON", "credentialId", "signature"]);
    assert.match(finish.box, B64URL);
    assert.equal(fromBase64Url(finish.box).length, 125);
    assert.deepEqual(node.state.vaultAnswers,["made"]);

    // Neither the passkey's answer nor the unlock secret goes anywhere.
    const prf = new Uint8Array(keys.seen.prf);
    const secret = await unlockSecret(new Uint8Array(prf));
    assert.equal(sentAnywhere(b.sent, prf), false);
    assert.equal(sentAnywhere(b.sent, secret), false);

    await client.signOut();
    assert.deepEqual(await client.signIn(keys), { answer: "unlocked" });
    // A new box each time.
    assert.notEqual(b.sent.at(-1).body.box, finish.box);
    assert.equal((await client.state())?.signedIn, true);

    // Another passkey's secret for the same credential: the vault's sentence, and signed in all the same.
    const other = device(ORIGIN, { prf: crypto.randomBytes(32) });
    other.made.push(keys.made[0]);
    await client.signOut();
    assert.deepEqual(await client.signIn(other), { answer: "refused", words: "This passkey cannot unlock the node's vault." });
    assert.equal((await client.state())?.signedIn, true);

    // The vault only records the passkey.
    node.state.vaultWaiting = true;
    assert.deepEqual(await client.signIn(keys), { answer: "waiting", words: WAITING });
    node.state.vaultWaiting = false;

    // The node's vault gave no challenge: no box is sent, and the node's words are shown.
    node.state.vaultSilent = true;
    const outcome = await client.signIn(keys);
    assert.equal("box" in b.sent.at(-1).body, false);
    assert.deepEqual(outcome, { answer: "refused", words: "The node's vault gave no challenge for this sign-in." });
});

test("a passkey that gives no secret signs in, and is told it cannot unlock", async () => {
    const node = adminLoginStandIn({ host: HOST, rootHost: "node.example", password: PASSWORD });
    const b = browser(node);
    const keys = device();
    const client = adminLogin(b.ask);
    // Enrolment is not failed by it; the words are.
    assert.deepEqual(await client.enroll(PASSWORD, keys), { answer: "no-prf", words: NO_PRF });
    assert.equal((await client.state())?.signedIn, true);
    assert.equal("box" in b.sent[3].body, false);
    await client.signOut();
    assert.deepEqual(await client.signIn(keys), { answer: "no-prf", words: NO_PRF });
    assert.equal((await client.state())?.signedIn, true);
    assert.deepEqual(node.state.vaultAnswers,["no-prf", "no-prf"]);
});

test("the page cannot seal: said as that, not as a passkey without a secret", async () => {
    const node = adminLoginStandIn({ host: HOST, rootHost: "node.example", password: PASSWORD });
    const b = browser(node);
    const keys = device(ORIGIN, { prf: crypto.randomBytes(32) });
    // A node whose challenge key is no point of the curve.
    const ask = async (path, init) => {
        const reply = await b.ask(path, init);
        if (path !== "/admin-login/begin") return reply;
        const body = await reply.json();
        return new Response(JSON.stringify({ ...body, vault: { ...body.vault, publicKey: toBase64Url(new Uint8Array(65).fill(4)) } }), { status: 200 });
    };
    const client = adminLogin(ask);
    assert.deepEqual(await client.enroll(PASSWORD, keys), { answer: "refused", words: NOT_SEALED });
    assert.equal("box" in b.sent.at(-1).body, false);
    assert.equal(NOT_SEALED.includes(hex(keys.seen.prf)), false);
});

test("an enrolment whose first sign-in is closed stands, and says the keys are locked", async () => {
    const node = adminLoginStandIn({ host: HOST, rootHost: "node.example", password: PASSWORD });
    const b = browser(node);
    const keys = device(ORIGIN, { prf: crypto.randomBytes(32) });
    const closing = { create: keys.create, get: async () => Promise.reject(Object.assign(new Error("The operation was not allowed."), { name: "NotAllowedError" })) };
    const client = adminLogin(b.ask);
    assert.deepEqual(await client.enroll(PASSWORD, closing), { answer: "not-asked", words: NOT_ASKED });
    const state = await client.state();
    assert.deepEqual([state?.enrolled, state?.signedIn],[true, true]);
    assert.deepEqual(node.state.vaultAnswers,[]);
    // The next sign-in makes the vault.
    assert.deepEqual(await client.signIn(keys), { answer: "made" });
});

test("a vault unlocked from the node's development secret is said so, on the banner", async () => {
    // `development` is the vault's own word, passed on by x-admin; absent is false.
    assert.deepEqual(parseVaultView({ state: "unlocked", development: true, admins:[], keys:[], secrets:[] }), { state: "unlocked", development: true });
    assert.deepEqual(parseVaultView({ state: "unlocked", development: false }), { state: "unlocked", development: false });
    assert.deepEqual(parseVaultView({ state: "locked", admins:[] }), { state: "locked", development: false });
    assert.deepEqual(parseVaultView({ state: "unlocked", development: "true" }), { state: "unlocked", development: false });
    for (const not of[undefined, null, "<!doctype html>",[], {}, { development: true }]) assert.equal(parseVaultView(not), undefined);

    assert.equal(DEVELOPMENT_VAULT, "Development vault secret in use.");
    assert.deepEqual(vaultBanner({ state: "unlocked", development: true }), { title: "Development vault", words: DEVELOPMENT_VAULT });
    for (const none of[{ state: "unlocked", development: false }, { state: "locked", development: false }, "absent", undefined]) assert.equal(vaultBanner(none), undefined);

    // Asked of the page's own host. A node without the route has no vault; a refusal, or no answer that is one, is not known.
    const sent = [];
    const answering = (status, body) => adminLogin(async (path, init) => (sent.push({ path, init }), new Response(JSON.stringify(body), { status })));
    assert.deepEqual(await answering(200, { state: "unlocked", development: true, thisCredential: null }).vault(), { state: "unlocked", development: true });
    assert.deepEqual([sent[0].path, sent[0].init.credentials, sent[0].init.cache],["/vault", "same-origin", "no-store"]);
    assert.equal(await answering(404, { error: "No such route" }).vault(), "absent");
    assert.equal(await answering(401, {}).vault(), undefined);
    assert.equal(await answering(503, { error: "the node has no vault yet" }).vault(), undefined);
    assert.equal(await answering(200,["not", "a", "view"]).vault(), undefined);
});

test("no screen but the sign-in's until the vault is unlocked", () => {
    const state = (o) => parseState({ enrolled: true, armed: false, signedIn: true, authorized: true, rpId: "x-admin.node.example", rootHost: "node.example", ...o });
    const vault = (word, development = false) => ({ state: word, development });
    // Signed in by passkey: the admin pages only while the vault is unlocked.
    assert.equal(gateScreen(state({}), vault("unlocked")), "admin");
    for (const closed of[vault("locked"), vault("none"), vault("anything else")]) assert.equal(gateScreen(state({}), closed), "sign-in");
    // Not known yet (not read, or the node did not say): not open. (The fault: showing the pages while the answer is on its way.)
    assert.equal(gateScreen(state({}), undefined), "sign-in");
    // The development secret unlocked it: that counts, whatever else the view says.
    assert.equal(gateScreen(state({}), vault("unlocked", true)), "admin");
    assert.equal(gateScreen(state({}), vault("locked", true)), "admin");
    assert.equal(vaultIsOpen(vault("none", true)), true);
    // A node that has no vault at all (no such route): the sign-in's own rule, as before.
    assert.equal(gateScreen(state({}), "absent"), "admin");
    // Whoever the sign-in's rule does not let in is not let in by an open vault.
    for (const open of[vault("unlocked"), vault("unlocked", true), "absent"]) {
        assert.equal(gateScreen(state({ signedIn: false, authorized: false }), open), "sign-in");
        assert.equal(gateScreen(state({ signedIn: false, authorized: true }), open), "sign-in");
        assert.equal(gateScreen(state({ enrolled: false, armed: true, signedIn: false }), open), "enroll");
        assert.equal(gateScreen(state({ enrolled: false, signedIn: false, authorized: false }), open), "not-armed");
    }
    // An admin by other means (a chain account, the node's own machine) on a node with no passkey: the pages only while the vault is open.
    const otherwise = state({ enrolled: false, signedIn: false, authorized: true });
    assert.equal(gateScreen(otherwise, vault("unlocked")), "admin");
    assert.equal(gateScreen(otherwise, vault("unlocked", true)), "admin");
    assert.equal(gateScreen(otherwise, "absent"), "admin");
    for (const closed of[vault("locked"), vault("none"), undefined]) assert.equal(gateScreen(otherwise, closed), "not-armed");
    assert.equal(gateScreen(state({ enrolled: false, armed: true, signedIn: false, authorized: true }), vault("none")), "enroll");
    // A node without the sign-in's routes is as it was.
    assert.equal(gateScreen(undefined, undefined), "open");

    // The one sentence of the sign-in screen for a session that is signed in and not let in.
    assert.equal(WAITING, "This passkey is waiting for another admin to approve it before it can unlock this node.");
    assert.equal(NO_PRF, "This passkey cannot unlock the node's keys. Use another passkey.");
    assert.equal(lockedWords(state({}), { answer: "waiting", words: WAITING }), WAITING);
    assert.equal(lockedWords(state({}), { answer: "no-prf", words: NO_PRF }), NO_PRF);
    assert.equal(lockedWords(state({}), { answer: "refused", words: "This passkey cannot unlock the node's vault." }), "This passkey cannot unlock the node's vault.");
    // Signed in before (a reload, a restart of the node, a lock): the node is locked.
    assert.equal(lockedWords(state({}), undefined), LOCKED);
    assert.equal(lockedWords(state({}), { answer: "unlocked" }), LOCKED);
    // Not signed in: nothing to say of the vault.
    assert.equal(lockedWords(state({ signedIn: false }), { answer: "waiting", words: WAITING }), undefined);
    assert.equal(lockedWords(undefined, undefined), undefined);
});

test("a passkey that gives its secret when it is made: one prompt, and the vault is unlocked with the enrolment", async () => {
    const node = adminLoginStandIn({ host: HOST, rootHost: "node.example", password: PASSWORD });
    const b = browser(node);
    const keys = device(ORIGIN, { prf: crypto.randomBytes(32), prfAtCreate: true });
    const client = adminLogin(b.ask);
    let told = 0;
    // (Fault: get() called although create() gave the secret.)
    assert.deepEqual(await client.enroll(PASSWORD, keys, () => (told += 1)), { answer: "made" });
    assert.equal(keys.seen.prompts, 1);
    assert.equal(keys.seen.get, undefined);
    assert.equal(told, 0);
    assert.deepEqual(b.sent.map((r) => r.path),["/admin-login/enroll/begin", "/admin-login/enroll/finish"]);
    const finish = b.sent[1].body;
    assert.deepEqual(Object.keys(finish).sort(),["algorithm", "authenticatorData", "box", "challenge", "clientDataJSON", "credentialId", "publicKey"]);
    assert.equal(fromBase64Url(finish.box).length, 125);
    assert.deepEqual(node.state.vaultAnswers,["made"]);
    assert.equal((await client.state())?.signedIn, true);
    assert.equal(sentAnywhere(b.sent, keys.seen.prf), false);
    assert.equal(sentAnywhere(b.sent, await unlockSecret(new Uint8Array(keys.seen.prf))), false);
    // Its sign-in afterwards presents the same secret.
    await client.signOut();
    assert.deepEqual(await client.signIn(keys), { answer: "unlocked" });
    assert.equal(keys.seen.prompts, 2);
});
