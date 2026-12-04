// What the node's answers say about who the visitor still is
// (src/lib/admin-watch.ts): which answers put it in doubt, and that many of
// them at once are one question to the node.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { adminWatch, oneAtATime } from "../src/lib/admin-watch.ts";

const ADMIN = "https://x-admin.node.example:8080";
/** A watcher, a `fetch` that answers each address with the status given for it (a function throws), and what was told. */
const world = (answers) => {
    const watch = adminWatch({ adminOrigin: ADMIN });
    const told = [];
    watch.onSuspicion((why) => told.push(why));
    const ask = watch.watched(async (input) => {
        const address = String(typeof input === "string" || input instanceof URL ? input : input.url);
        const answer = Object.entries(answers).find(([part]) => address.includes(part))?.[1] ?? 200;
        if (typeof answer === "function") throw answer();
        return new Response(answer === 204 ? null : "x", { status: answer });
    });
    return { watch, told, ask };
};

test("a 401 from any of the node's hosts puts it in doubt: the admin host's routes, another service's, the chain token's, the admin token's", async () => {
    for (const address of [
        "/native/admin/status",
        "/native/admin/perf",
        "/config",
        "/admin_login",
        "/admin-login/token",
        `${ADMIN}/native/admin/health/range?from=1&to=2&points=1`,
        "https://x-peers.node.example:8080/graphql",
        "https://transact.node.example:8080/stats",
        "https://node.example:8080/anything",
    ]) {
        const w = world({ [address.replace(ADMIN, "")]: 401 });
        const reply = await w.ask(address, { method: "GET" });
        assert.equal(reply.status, 401, "the answer is given back as it came");
        assert.deepEqual(w.told, ["unauthorized"], address);
    }
});

test("an answer that is not a refusal says nothing, whatever it is", async () => {
    const w = world({ "/a": 200, "/b": 404, "/c": 403, "/d": 500, "/e": 503, "/f": 204 });
    for (const path of ["/a", "/b", "/c", "/d", "/e", "/f"]) await w.ask(path);
    assert.deepEqual(w.told, []);
});

test("the sign-in's own routes are the sign-in screens' to answer for, and another site's answers are nobody's", async () => {
    const w = world({ "": 401 });
    for (const address of [
        "/admin-login/state",
        "/admin-login/enroll/begin",
        "/admin-login/finish",
        "/admin-login/out",
        "https://example.org/native/admin/status",
        "https://x-peers.other.example:8080/graphql",
        "https://x-peers.node.example:9090/graphql",
        "http://x-peers.node.example:8080/graphql",
        "https://badnode.example:8080/x",
    ])
        await w.ask(address);
    assert.deepEqual(w.told, []);
    // (A Request and a URL are read as a string is.)
    await w.ask(new URL("/native/admin/status", ADMIN));
    await w.ask(new Request(`${ADMIN}/native/admin/keys`));
    assert.deepEqual(w.told, ["unauthorized", "unauthorized"]);
});

test("no answer at all: unreachable, and the failure is the caller's as before; a request the page gave up says nothing", async () => {
    const w = world({ "/native/admin/status": () => new TypeError("Failed to fetch"), "/native/admin/perf": () => Object.assign(new Error("aborted"), { name: "AbortError" }), "example.org": () => new TypeError("Failed to fetch") });
    await assert.rejects(w.ask("/native/admin/status"), /Failed to fetch/);
    assert.deepEqual(w.told, ["unreachable"]);
    await assert.rejects(w.ask("/native/admin/perf"), /aborted/);
    await assert.rejects(w.ask("https://example.org/x"), /Failed to fetch/);
    assert.deepEqual(w.told, ["unreachable"]);
});

test("a WebSocket that closes: one that never opened was refused or found nobody, one that was open is lost", () => {
    const w = world({});
    w.watch.socketClosed(false);
    w.watch.socketClosed(true);
    assert.deepEqual(w.told, ["unauthorized", "unreachable"]);
});

test("a listener that has left hears nothing", async () => {
    const watch = adminWatch({ adminOrigin: ADMIN });
    const told = [];
    const leave = watch.onSuspicion((why) => told.push(why));
    leave();
    await watch.watched(async () => new Response("x", { status: 401 }))("/native/admin/status");
    assert.deepEqual(told, []);
});

test("many refusals at once are one question to the node, and never two at a time", async () => {
    let now = 0;
    const timers = [];
    let runs = 0;
    let finish;
    const go = oneAtATime(
        () => {
            runs += 1;
            return new Promise((done) => (finish = done));
        },
        { gap: 1000, now: () => now, setTimer: (again, ms) => timers.push({ again, ms }) },
    );
    // Six panels are refused in the same moment.
    for (let i = 0; i < 6; ++i) void go();
    assert.equal(runs, 1);
    finish();
    await new Promise((r) => setImmediate(r));
    // The ones that came while it ran are one more, and not before the gap has passed.
    assert.equal(runs, 1);
    assert.deepEqual(timers.map((t) => t.ms), [1000]);
    void go();
    void go();
    assert.equal(timers.length, 1, "one wait, however many ask");
    now = 1000;
    timers.shift().again();
    assert.equal(runs, 2);
    finish();
    await new Promise((r) => setImmediate(r));
    assert.equal(timers.length, 0, "nothing more is due");
    // Later, a single refusal: asked at once.
    now = 5000;
    void go();
    assert.equal(runs, 3);
    finish();
});
