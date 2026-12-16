// Where the page is and what it then does; what a refusal says (site/js/ways.js); and the data layer acting on
// it (site/js/data.js, run here against a library that records what was asked of it).
//   node --test tests/ways.test.cjs      (./build.sh test runs it)
const test = require("node:test");
const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const vm = require("node:vm");
const ways = require("../site/js/ways.js");

test("only in Home's frame, with Home carrying, is anything asked", () => {
    assert.deepEqual(ways.where(true, { account: "alice", supervisor: true }), { go: true });
    assert.deepEqual(ways.where(false, { account: "alice", supervisor: true }), { ask: true, account: "alice" });
    for (const hello of [null, { account: null, supervisor: false }, { account: "alice", supervisor: false }, { account: "alice" }]) {
        const at = ways.where(false, hello);
        assert.equal(at.ask, undefined, JSON.stringify(hello));
        assert.equal(at.go, undefined, JSON.stringify(hello));
        assert.ok(at.sentence.endsWith("."), JSON.stringify(hello));
    }
    assert.equal(ways.where(false, null).sentence, "Teams opens inside Home.");
    assert.equal(ways.where(false, { account: null, supervisor: false }).sentence, "Sign in to Home to use Teams.");
    assert.equal(ways.where(false, { account: "alice", supervisor: false }).sentence, "Teams cannot reach your keys in this browser yet.");
});

test("a refusal is a sentence, and what the machinery said is kept for Details", () => {
    assert.deepEqual(ways.refusal("vault-apart: this browser keeps your vault apart from this page: this app's keys cannot be used here"), {
        message: "Teams cannot reach your keys in this browser yet.",
        detail: "this browser keeps your vault apart from this page: this app's keys cannot be used here",
    });
    assert.equal(ways.refusal("vault-locked: your vault is locked on this device: open it with your passkey").message, "Your keys are locked on this device. Unlock them in Home, then try again.");
    // A kind is taken off; a plugin's own sentence with a colon in it is left whole.
    assert.deepEqual(ways.refusal("declined: you said no"), { message: "you said no" });
    assert.deepEqual(ways.refusal("bob: not an account"), { message: "bob: not an account" });
    // Words that only resemble the vault's are not the vault's refusal.
    assert.deepEqual(ways.refusal("this browser keeps your vault apart"), { message: "this browser keeps your vault apart" });
});

test("the kinds are the runtime's own list", () => {
    const source = readFileSync(join(__dirname, "../../../../rust/psibase_client_plugin/src/lib.rs"), "utf8");
    const mod = source.slice(source.indexOf("pub mod kind {"));
    const value = Object.fromEntries([...mod.matchAll(/pub const ([A-Z_]+): &str = "([a-z-]+)";/g)].map((m) => [m[1], m[2]]));
    const all = mod.slice(mod.indexOf("pub const ALL"), mod.indexOf("];"));
    const kinds = [...all.matchAll(/^\s+([A-Z_]+),$/gm)].map((m) => value[m[1]]);
    assert.ok(kinds.length >= 19 && kinds.every(Boolean));
    assert.deepEqual([...ways.KINDS].sort(), kinds.sort());
});

// ---- the data layer, on a library that records ----
const layer = readFileSync(join(__dirname, "../site/js/data.js"), "utf8");
const run = async ({ top, hello, answer }) => {
    const asked = { plugins: 0, calls: [], replaced: [], presented: 0, every: 0, frames: 0 };
    const plugin = {
        call: async (method, args) => (asked.calls.push(method), answer ? answer(method, args) : {}),
        on() {},
        onSession() {},
    };
    const library = {
        account: { ready: Promise.resolve(hello ? hello.account : null) },
        appAddressInDock: (path, hash) => `https://home.net.example/@teams${path}${hash}`,
        clientPlugin: () => (asked.plugins++, plugin),
        dock: {
            ready: Promise.resolve(hello),
            peer: { onMessage() {}, present: async () => void asked.presented++, isPresent: async () => false, send: async () => {} },
            every: () => void asked.every++,
        },
        ownsTab: () => top,
        quietField: (input) => input,
    };
    const window = { TeamsWays: ways };
    const context = vm.createContext({
        window,
        __library: library,
        location: { pathname: "/", search: "?open=dev", hash: "#x", replace: (to) => asked.replaced.push(to) },
        localStorage: { getItem: () => null, setItem() {}, removeItem() {}, length: 0, key: () => null },
        document: { createElement: () => (asked.frames++, {}) },
        URL,
        Blob,
    });
    const at = layer.indexOf('from "/common/common-lib.js";');
    assert.ok(at > 0 && layer.indexOf("import ", at) < 0, "the layer has one import, the library");
    vm.runInContext(`(async () => {${layer.replace(/^import (\{[^}]+\}) from "\/common\/common-lib\.js";$/m, "const $1 = __library;")}\n})()`, context);
    await new Promise((resolve) => setImmediate(resolve));
    return { asked, data: window.TeamsData };
};

test("in Home with Home carrying: the plugin is made once and the calls go to it", async () => {
    const { asked, data } = await run({ top: false, hello: { account: "alice", supervisor: true }, answer: (method) => (method === "session" ? { account: "alice", name: "Alice" } : []) });
    assert.deepEqual(await data.start(), { ask: true, account: "alice" });
    assert.deepEqual(await data.session(), { account: "alice", name: "Alice" });
    assert.deepEqual(await data.teams(), []);
    assert.deepEqual([asked.plugins, asked.calls, asked.replaced, asked.presented, asked.every, asked.frames], [1, ["session", "teams"], [], 1, 1, 0]);
});

test("where Home does not carry, no plugin is made, nothing is said to the dock, and a call is refused in a sentence", async () => {
    for (const hello of [null, { account: null, supervisor: false }, { account: "alice", supervisor: false }]) {
        const { asked, data } = await run({ top: false, hello });
        const at = await data.start();
        assert.equal(at.ask, undefined);
        await assert.rejects(data.createTeam("Probe"), { message: at.sentence });
        assert.deepEqual([asked.plugins, asked.calls, asked.presented, asked.every, asked.frames], [0, [], 0, 0, 0], JSON.stringify(hello));
    }
});

test("at its own address the tab goes to Home's address for the same place, and nothing is asked", async () => {
    const { asked } = await run({ top: true, hello: null });
    assert.deepEqual([asked.replaced, asked.plugins, asked.calls], [["https://home.net.example/@teams/?open=dev#x"], 0, []]);
});

test("the vault's refusal, carried back by Home, is the plain sentence with the vault's words under Details", async () => {
    const { data } = await run({
        top: false,
        hello: { account: "alice", supervisor: true },
        answer: () => Promise.reject(new Error("vault-apart: this browser keeps your vault apart from this page: this app's keys cannot be used here")),
    });
    await assert.rejects(data.createTeam("Probe"), { message: "Teams cannot reach your keys in this browser yet.", detail: "this browser keeps your vault apart from this page: this app's keys cannot be used here" });
});
