// THE PAGE KEEPS NOTHING OF THE NODE ADMIN'S SECRET KEY
// (gofractally/psibase#3019): not in any storage, log, address or module
// variable once it was used.
//
// WHAT THIS CAN SHOW, AND WHAT IT CANNOT.
//
//   Shown, by running the page's own code:
//   - making, reading and using a key touches no storage, no cookie, no
//     address, no log and no timer, and asks nothing of the network but
//     what the caller sends (every such thing of a browser is a trap here);
//   - the bytes handed to the page are zeros when it is done with them;
//   - the array that held them is not reachable from anything afterwards:
//     the collector takes it (which it does not, while a module, a closure
//     or a cache still points at it; a control case shows the collector
//     tells the two apart in this run);
//   - nothing a module exports holds the key, its text, or the unlock
//     secret made from it.
//
//   Shown only of the source as it is written (the last case):
//   - the files that handle a key have nothing at module level that can
//     change, so no COPY of a key can be kept there between two calls. The
//     collector cannot show this: a copy is another object.
//
//   Not shown here:
//   - a text cannot be wiped. The key's text (what the person typed, what
//     the screen shows of a made key) lives in the field and in the
//     screen's own state until that screen closes, and in the browser's
//     memory until the collector takes it;
//   - what the clipboard, the password manager and the browser's own form
//     memory keep: that is theirs, and is asked for;
//   - the screens themselves (the .tsx files) are not run by this runner.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import nodeCrypto from "node:crypto";
import { readFileSync } from "node:fs";
import test, { mock } from "node:test";
import v8 from "node:v8";
import vm from "node:vm";

// ------------------------------------------------ a browser's places to keep something: each one a trap

/** What was touched, by name. */
const touched = [];
const trap = (name) =>
    new Proxy(function () {}, {
        get: (_, member) => {
            if (typeof member === "symbol" || member === "then") return undefined;
            touched.push(`${name}.${String(member)}`);
            return trap(`${name}.${String(member)}`);
        },
        set: (_, member) => {
            touched.push(`${name}.${String(member)} =`);
            return true;
        },
        apply: () => {
            touched.push(`${name}()`);
            return undefined;
        },
        construct: () => {
            touched.push(`new ${name}`);
            return {};
        },
    });
for (const name of ["localStorage", "sessionStorage", "indexedDB", "caches", "cookieStore", "document", "history", "location", "window", "BroadcastChannel", "postMessage", "open"])
    Object.defineProperty(globalThis, name, { configurable: true, get: () => (touched.push(name), trap(name)), set: () => touched.push(`${name} =`) });
for (const name of ["fetch", "setTimeout", "setInterval"]) mock.method(globalThis, name, () => (touched.push(`${name}()`), undefined));
const logged = [];
/** The runner's own warnings as it loads a file (that TypeScript is read, that the package names no module type): not the page's. */
const ofTheRunner = (said) => typeof said[0] === "string" && /^\(node:\d+\) (\[\w+\] )?\w*Warning: /.test(said[0]);
for (const method of ["log", "info", "warn", "error", "debug", "trace", "dir", "table"])
    mock.method(console, method, (...said) => void (ofTheRunner(said) || logged.push([method, ...said])));

// The page's own code, loaded after the traps: what a module does as it loads is caught too.
const key = await import("../src/lib/admin-key.ts");
const setup = await import("../src/lib/admin-key-setup.ts");
const login = await import("../src/lib/admin-login.ts");
const vaultAdminModule = await import("../src/lib/vault-admin.ts");
const vaultBox = await import("../src/lib/vault-box.ts");
const proof = await import("../src/lib/admin-key-proof.ts");
const route = await import("../src/lib/admin-key-route.ts");
const touch = await import("../src/lib/vault-touch.ts");
const { adminLoginStandIn } = await import("../e2e/admin-login-standin.mjs");
const { nodeCurve } = await import("./fixtures/admin-key/node-curve.mjs");
const modules = { key, setup, login, vaultAdminModule, vaultBox, proof, route, touch };

const hex = (bytes) => Buffer.from(bytes).toString("hex");

const BYTES = "6666666666666666666666666666666666666666666666666666666666666666";
const TEXT = "KzemDKfhswSFieJS1XgU29YjknoABw1wW8BjeXVA3eAnkWMXJ7Di";
/** The unlock secret of those bytes (the vault crate's vector). */
const UNLOCK = "32f8c80765f8ad5cf66a3324b1f95747ec963a95e85f4e0367e1433a0c0cb97e";
/** Every form in which the key or what is made of it could be kept as text. */
const FORMS = [BYTES, UNLOCK].flatMap((h) => [h, h.toUpperCase(), Buffer.from(h, "hex").toString("base64"), Buffer.from(h, "hex").toString("base64url")]).concat(TEXT);

/** A node that gives a challenge and takes any change: what is sent to it is kept, to be looked through. */
const node = () => {
    const sent = [];
    const fetch = async (address, init = {}) => {
        sent.push(`${address} ${typeof init.body === "string" ? init.body : ""}`);
        const json = (body) => new Response(JSON.stringify(body), { status: 200 });
        if (address !== "/vault/challenge") return json({ state: "unlocked", development: false, keys: [], secrets: [] });
        const challenge = nodeCrypto.createECDH("prime256v1");
        challenge.generateKeys();
        return json({ publicKey: login.toBase64Url(challenge.getPublicKey()), nonce: login.toBase64Url(nodeCrypto.randomBytes(32)) });
    };
    return { sent, fetch };
};

/** A node of the key's way in that takes whatever it is given and keeps none of it (`hold`: told of each array it was handed). */
const taking = (hold) => ({
    keyPassword: async () => undefined,
    enrollKey: async (_password, bytes) => {
        assert.equal(hex(hold("a set-up's key", bytes)), BYTES);
        return { answer: "made" };
    },
    signInKey: async (bytes) => {
        assert.equal(hex(hold("a sign-in's key", bytes)), BYTES);
        return { answer: "unlocked" };
    },
});

/**
 * Everything the page does with a key, once: made, written, read, used to
 * set up, to sign in, and for two changes to the vault. Returns the arrays
 * that held a key's bytes, each behind a weak reference ONLY (so that
 * nothing here keeps one), and what was sent.
 */
const everything = async () => {
    const held = [];
    const hold = (name, bytes) => (held.push([name, new WeakRef(bytes), bytes.length]), bytes);
    const wiped = [];
    const n = node();
    const vault = vaultAdminModule.vaultAdmin(n.fetch);
    const ask = async () => {
        const bytes = hold("a touch's key", await key.readKey(TEXT));
        wiped.push(bytes);
        return bytes;
    };

    // Made and written.
    const drawn = hold("makeKey", key.makeKey());
    assert.equal((await key.writeKey(drawn)).length, 52);
    drawn.fill(0);
    let source;
    const text = await key.newKeyText((bytes) => ((source = hold("newKeyText", bytes)), crypto.getRandomValues(bytes)));
    wiped.push(source);
    source = undefined;
    assert.match(text, /^[KL]/);
    // Read, and used.
    hold("readKey", await key.readKey(TEXT)).fill(0);
    await key.withKey(TEXT, async (bytes) => void wiped.push(hold("withKey", bytes)));
    await assert.rejects(key.withKey(TEXT, async (bytes) => Promise.reject(new Error(String(wiped.push(hold("withKey, refused", bytes)))))));
    // The screens' own steps.
    const keep = (name, bytes) => (wiped.push(bytes), hold(name, bytes));
    await setup.finishMadeKey(taking(keep), "the one-time password", TEXT, true);
    await setup.setUpOwnKey(taking(keep), "the one-time password", TEXT);
    await setup.signInByKey(taking(keep), TEXT);
    // The vault's changes.
    await vault.touchByKey(ask);
    await vault.change("set-secret", "x-signup.github", { key: ask, development: false, value: "v" });
    await vault.change("remove-secret", "x-signup.github", { key: ask, development: false });
    // The key's own way in, against a stand-in node: set up, signed out, signed in. The sign-in key's scalar is
    // followed too (each array the curve was handed).
    const standIn = adminLoginStandIn({ host: "x-admin.node.example:8080", rootHost: "node.example", password: "a-one-time-password" });
    let cookie = "";
    const curve = nodeCurve();
    const keys = route.keyRoute(async (path, init = {}) => {
        const text = typeof init.body === "string" ? init.body : "";
        n.sent.push(`${path} ${text}`);
        const answer = standIn.handle(init.method ?? "GET", path, { origin: "https://x-admin.node.example:8080", ...(cookie ? { cookie } : {}) }, text);
        if (answer.cookie !== undefined) cookie = answer.cookie.split(";")[0];
        return new Response(answer.body, { status: answer.status });
    }, curve, "x-admin.node.example");
    await keys.keyPassword("a-one-time-password");
    await setup.setUpOwnKey({ enrollKey: (password, bytes) => keys.enrollKey(password, keep("the set-up's request", bytes)) }, "a-one-time-password", TEXT);
    cookie = "";
    await setup.signInByKey({ signInKey: (bytes) => keys.signInKey(keep("the sign-in's request", bytes)) }, TEXT);
    assert.equal(curve.seen.length, 4);
    for (const scalar of curve.seen) wiped.push(hold("the sign-in key's scalar", scalar));
    curve.seen.length = 0;
    // The key this test knows is the LAST one written, as it is the last one read: what would keep "the last key" or
    // "the last text" keeps one that the walk through the exports can tell.
    const known = hold("writeKey", new Uint8Array(Buffer.from(BYTES, "hex")));
    assert.equal(await key.writeKey(known), TEXT);
    known.fill(0);

    for (const bytes of wiped) assert.equal(hex(bytes), "00".repeat(32), "a key was not wiped when it was done with");
    return { held, sent: n.sent };
};

// The collector, asked to run now (this process only).
v8.setFlagsFromString("--expose-gc");
const collect = vm.runInNewContext("gc");
/** A turn of the event loop (the real one: the trap above stands only in the page's way), then a full collection; three times. */
const settle = async () => {
    for (let round = 0; round < 3; ++round) {
        await new Promise((done) => setImmediate(done));
        collect();
    }
};

test("making, reading and using a key touches no storage, cookie, address, log or timer, and sends only what the caller sends", async () => {
    // (Nothing is cleared first: what the files did as they were loaded counts.)
    const { sent } = await everything();
    assert.deepEqual(touched, [], "the page reached for a place to keep or send something");
    assert.deepEqual(logged, [], "the page wrote to the log");
    // What went to the node: the vault's own paths, and nothing of the key or of the unlock secret in the clear.
    assert.equal(sent.length, 10);
    for (const request of sent) {
        assert.match(request, /^\/(vault\/(challenge|set-secret|remove-secret)|admin-login\/key\/(enroll\/)?(begin|finish)) /);
        for (const form of FORMS) assert.equal(request.includes(form), false, "a request holds the key");
    }
});

test("nothing a module exports holds the key, its text or the unlock secret after its use", async () => {
    await everything();
    const seen = new Set();
    const found = [];
    const look = (value, where, depth) => {
        if (depth > 6 || value === null || value === undefined) return;
        if (typeof value === "string") {
            if (FORMS.some((form) => value.includes(form))) found.push(where);
            return;
        }
        if (typeof value !== "object" && typeof value !== "function") return;
        if (seen.has(value)) return;
        seen.add(value);
        if (ArrayBuffer.isView(value)) {
            const bytes = hex(new Uint8Array(value.buffer, value.byteOffset, value.byteLength));
            if (bytes.includes(BYTES) || bytes.includes(UNLOCK)) found.push(where);
            return;
        }
        for (const member of Reflect.ownKeys(value)) {
            if (member === "prototype" || member === "caller" || member === "arguments") continue;
            let next;
            try {
                next = value[member];
            } catch {
                continue;
            }
            look(next, `${where}.${String(member)}`, depth + 1);
        }
    };
    for (const [name, module] of Object.entries(modules)) look(module, name, 0);
    assert.deepEqual(found, []);
    // (The walk does look into what a module exports: it finds what is there.)
    assert.ok(seen.has(key.KEY_FAULTS) && seen.has(key.readKey) && seen.has(login.adminLogin));
    // And the words of a refusal cannot be made to carry anything: they are fixed.
    assert.ok(Object.isFrozen(key.KEY_FAULTS));
});

test("the array that held a key is not reachable once it was used: the collector takes every one", async () => {
    // THE CONTROL: this run's collector takes what nothing points at, and leaves what something does. Without it a
    // collector that did not run would make the case below fail for no fault of the page; and one that took
    // everything would make it pass for no merit.
    const kept = [];
    const control = (() => {
        const pointedAt = new Uint8Array(32).fill(1);
        kept.push(pointedAt);
        return { pointedAt: new WeakRef(pointedAt), dropped: new WeakRef(new Uint8Array(32).fill(2)) };
    })();
    const { held } = await everything();
    await settle();
    assert.ok(control.pointedAt.deref(), "the control: an array that IS kept was collected");
    assert.equal(control.dropped.deref(), undefined, "the control: the collector did not run, so this run can show nothing");

    // Every array that held a key, from each way a key comes to the page. (The fault: a module, a closure or a cache
    // that still holds one. `let last = key` at the top of a file is enough to fail this.)
    assert.equal(held.length, 18);
    for (const [name, ref, length] of held) {
        assert.equal(length, 32, name);
        assert.equal(ref.deref(), undefined, `${name}: the array that held the key is still reachable from the page`);
    }
    assert.equal(kept.length, 1);
});

test("the files that handle a key have nothing at module level that can change, and no place to put one", () => {
    // OF THE SOURCE, NOT OF A RUN. A copy of a key (another array, or its text) kept between two calls needs
    // something that outlives a call: a module's variable, or a table that can be written to. The file that makes
    // and reads keys has neither: every name at its top level is a constant whose value cannot change (a text, a
    // number, a frozen table), a function, a class or a type.
    const source = (file) =>
        readFileSync(new URL(`../src/lib/${file}`, import.meta.url), "utf8")
            .replace(/\/\*[\s\S]*?\*\//g, "")
            .replace(/^\s*\/\/.*$/gm, "");
    for (const file of ["admin-key.ts", "admin-key-setup.ts", "admin-key-proof.ts", "admin-key-route.ts"]) {
        const text = source(file);
        const lines = text.split("\n");
        let constants = 0;
        lines.forEach((line, at) => {
            if (!/^\S/.test(line)) return;
            assert.doesNotMatch(line, /^(export\s+)?(let|var)\b/, `${file}: ${line}`);
            const constant = /^(?:export\s+)?const\s+\w+.*?\s=(?:\s+(.*))?$/.exec(line);
            if (!constant) return;
            constants += 1;
            // Its value, which may start on the next line: a text, a number, a frozen table, a function (arrow, async
            // or generic), a class.
            const value = (constant[1] ?? "").trim() || (lines.slice(at + 1).find((next) => next.trim()) ?? "").trim();
            assert.match(value, /^("|'|`|\d|Object\.freeze\(|\(|async\b|<|class\b|function\b)/, `${file}: ${line}`);
        });
        assert.ok(constants >= 3, file);
        // No place of a browser's to keep or send something, no log, no timer; and nothing of another file's but types and the key's own functions.
        assert.doesNotMatch(text, /localStorage|sessionStorage|indexedDB|cookie|console\.|history\.|location\b|setTimeout|setInterval|globalThis|window\.|fetch\(|new Map|new Set|WeakMap/, file);
    }
    assert.doesNotMatch(source("admin-key.ts"), /^\s*import\b/m, "admin-key.ts imports nothing: only the browser's own");
    for (const [, from] of source("admin-key-setup.ts").matchAll(/from\s+"([^"]+)"/g)) assert.match(from, /^\.\/(admin-key|admin-login)\.ts$/);
    // What makes the proof imports nothing either; what sends it, only the proof and the sign-in's file: no package.
    assert.doesNotMatch(source("admin-key-proof.ts"), /^\s*import\b/m, "admin-key-proof.ts imports nothing: only the browser's own");
    assert.ok([...source("admin-key-route.ts").matchAll(/from\s+"([^"]+)"/g)].length === 2);
    for (const [, from] of source("admin-key-route.ts").matchAll(/from\s+"([^"]+)"/g)) assert.match(from, /^\.\/(admin-key-proof|admin-login)\.ts$/);
    // The two older files a key passes through have no variable at module level either.
    for (const file of ["vault-admin.ts", "vault-box.ts", "admin-login.ts"])
        for (const line of source(file).split("\n")) assert.doesNotMatch(line, /^(export\s+)?(let|var)\b/, `${file}: ${line}`);
});
