// THE SIGN-IN IS SELF-CONTAINED. A node whose vault is not unlocked answers
// x-admin's host and no other (every other host: 503), so the admin page's
// document, its scripts and styles, and everything the sign-in asks must be
// on the page's own host.
//
// What this catches: an absolute or sibling-host URL added to index.html
// (a font, a script from a CDN, the shared library from another app's
// host), to the styles (`@import`, `url()`), or to the built bundle (a host
// that is not in the list below, which names the ones that are in the
// bundle as text and are never fetched); and a request of the sign-in's
// client code that is not a path on the page's own host. The built files
// are read where a build has made them (dist/); the source document and
// the client code always.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import { adminLoginStandIn } from "../e2e/admin-login-standin.mjs";
import { adminLogin, toBase64Url } from "../src/lib/admin-login.ts";

const ui = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const dist = path.join(ui, "dist");
const built = fs.existsSync(path.join(dist, "index.html"));

/** A path on the page's own host: `/x`, never `//host/x`, a scheme, or a relative climb. */
const ownPath = (address) => typeof address === "string" && /^\/(?!\/)/.test(address) && !address.includes("://");

/** Every address a document has the browser fetch. */
const fetchedBy = (html) => [...html.matchAll(/<(?:script|link|img|iframe|source|video|audio|embed|object)\b[^>]*?\b(?:src|href|data)\s*=\s*["']([^"']*)["']/gi)].map((m) => m[1]);

/**
 * Hosts written in the bundle that nothing fetches: XML namespaces, links in error messages and licence texts; and
 * `x.invalid`, a name that can never be anybody's host, which the shared library reads a request's path against
 * (common-lib, src/read-floor.ts: `new URL(url, "https://x.invalid/").pathname`).
 */
const TEXT_ONLY = new Set(["x.invalid", "www.w3.org", "react.dev", "fb.me", "tailwindcss.com", "www.dicebear.com", "creativecommons.org", "json-schema.org", "stuk.github.io", "github.com", "purl.org"]);

test("the document fetches nothing from another host", () => {
    for (const file of[path.join(ui, "index.html"), ...(built ? [path.join(dist, "index.html")] : [])]) {
        const html = fs.readFileSync(file, "utf8");
        const fetched = fetchedBy(html);
        assert.ok(fetched.length >= 2, `${file}: the entry script and the icon were not found`);
        for (const address of fetched) assert.ok(ownPath(address), `${file} fetches ${address}`);
        assert.equal(/<base\b/i.test(html), false, `${file} has a <base>`);
        assert.equal(/@import|url\(\s*["']?(?!data:)/i.test(html), false, `${file} has a style that fetches`);
    }
    // The check itself: what it is there to catch.
    assert.deepEqual(fetchedBy('<script src="https://cdn.example/x.js"></script><link href="//fonts.example/a.css" rel="stylesheet">').map(ownPath),[false, false]);
    assert.equal(ownPath("/assets/index.js"), true);
    for (const other of["//x-packages.node.example/common/common-lib.js", "https://x-admin.node.example/a.js", "../a.js", "a.js", ""]) assert.equal(ownPath(other), false, other);
});

test("the built styles and scripts name no other host", { skip: built ? false : "no build of the page here (dist/)" }, () => {
    const assets = fs.readdirSync(path.join(dist, "assets"));
    // The shared library is in the bundle: the page's scripts are its own two files, and the worker that builds a
    // boot's transactions (src/lib/boot-worker.ts), which is held to the same below.
    assert.deepEqual(assets.filter((name) => name.endsWith(".js")).map((name) => name.replace(/-[^.]{8}\.js$/, ".js")).sort(),["boot-worker.js", "index.js", "vendor.js"]);
    // (Nothing of the page's is built beside `assets`: a script there would be one this test does not read.)
    assert.deepEqual(fs.readdirSync(dist).filter((name) => /\.(js|wasm)$/.test(name)), []);
    for (const name of assets) {
        if (name.endsWith(".css")) {
            const css = fs.readFileSync(path.join(dist, "assets", name), "utf8");
            assert.equal(/@import/i.test(css), false, `${name} imports a style sheet`);
            for (const[, address] of css.matchAll(/url\(\s*["']?([^"')]*)/gi)) assert.ok(address.startsWith("data:") || ownPath(address), `${name} fetches ${address}`);
        }
        if (name.endsWith(".js")) {
            const js = fs.readFileSync(path.join(dist, "assets", name), "utf8");
            for (const[, host] of js.matchAll(/https?:\/\/([A-Za-z0-9.-]+\.[a-z]{2,})/g)) assert.ok(TEXT_ONLY.has(host), `${name} names the host ${host}`);
            // What the bundle loads by itself (its wasm) is its own files.
            for (const[, address] of js.matchAll(/new URL\("([^"]*)",\s*import\.meta\.url\)/g)) assert.ok(ownPath(address), `${name} loads ${address}`);
            assert.equal(/import\(\s*["'](?:https?:)?\/\//.test(js), false, `${name} imports a module from another host`);
        }
    }
});

test("from the first question to a completed sign-in, every request is a path on the page's own host", async () => {
    const HOST = "x-admin.node.example:8080";
    const node = adminLoginStandIn({ host: HOST, rootHost: "node.example", password: "a-one-time-password" });
    const asked = [];
    let cookie = "";
    const ask = async (address, init = {}) => {
        asked.push(address);
        const method = init.method ?? "GET";
        const answer = node.handle(method, address, { ...(method === "POST" ? { origin: `https://${HOST}` } : {}), ...(cookie ? { cookie } : {}) }, typeof init.body === "string" ? init.body : "") ?? { status: 404, body: "{}" };
        if (answer.cookie !== undefined) cookie = answer.cookie.split(";")[0];
        return new Response(answer.status === 204 ? null : answer.body, { status: answer.status });
    };
    const made = [];
    const sign = (key, auth, client) => crypto.sign("sha256", Buffer.concat([auth, crypto.createHash("sha256").update(client).digest()]), key);
    const clientData = (type, challenge) => new TextEncoder().encode(JSON.stringify({ type, challenge: toBase64Url(challenge), origin: `https://${HOST}`, crossOrigin: false }));
    const authData = (rpId) => new Uint8Array([...crypto.createHash("sha256").update(rpId).digest(), 0x05, 0, 0, 0, 1]);
    const whole = (b) => b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength);
    const passkeys = {
        create: async ({ publicKey }) => {
            const pair = crypto.generateKeyPairSync("ec", { namedCurve: "prime256v1" });
            const id = new Uint8Array(crypto.randomBytes(16));
            made.push({ id, key: pair.privateKey });
            return { rawId: whole(id), response: { clientDataJSON: whole(clientData("webauthn.create", publicKey.challenge)), getAuthenticatorData: () => whole(authData(publicKey.rp.id)), getPublicKey: () => whole(new Uint8Array(pair.publicKey.export({ format: "der", type: "spki" }))), getPublicKeyAlgorithm: () => -7 } };
        },
        get: async ({ publicKey }) => {
            const client = clientData("webauthn.get", publicKey.challenge);
            const auth = authData(publicKey.rpId);
            const first = whole(new Uint8Array(crypto.createHmac("sha256", "device").update(publicKey.extensions.prf.eval.first).digest()));
            return { rawId: whole(made[0].id), response: { clientDataJSON: whole(client), authenticatorData: whole(auth), signature: whole(new Uint8Array(sign(made[0].key, auth, client))) }, getClientExtensionResults: () => ({ prf: { results: { first } } }) };
        },
    };
    const client = adminLogin(ask);
    await client.state();
    assert.deepEqual(await client.enroll("a-one-time-password", passkeys), { answer: "made" });
    await client.signOut();
    await client.state();
    assert.deepEqual(await client.signIn(passkeys), { answer: "unlocked" });
    await client.state();
    // What the banner asks while the vault is locked or waiting.
    await client.vault();
    assert.deepEqual([...new Set(asked)].sort(),["/admin-login/begin", "/admin-login/enroll/begin", "/admin-login/enroll/finish", "/admin-login/finish", "/admin-login/out", "/admin-login/state", "/vault"]);
    for (const address of asked) assert.ok(ownPath(address), `the sign-in asked ${address}`);
});
