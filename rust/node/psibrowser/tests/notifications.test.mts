// Run with node --test tests/notifications.test.mts. This WebKit stub never
// talks to macOS or requires a signed app, a private key or a network.
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

const origin = "https://home.net.test";
const source = readFileSync(new URL("../src/notifications.js", import.meta.url), "utf8")
    + "('https://home.net.test', [7,7,7,7,7,7,7,7,7,7,7,7,7,7,7,7]);";

interface Bridge {
    permission(): Promise<string>;
    requestPermission(): Promise<string>;
    show(id: string, title: string, body: string, quiet?: boolean): Promise<void>;
    clear(id: string): Promise<void>;
}

function mock(send: (frame: Uint8Array) => Promise<string>, where = origin, main = true) {
    const frames: Uint8Array[] = [];
    const userActivation = {isActive: false};
    const handler = {postMessage(bytes: number[]) {
        const frame = Uint8Array.from(bytes);
        frames.push(frame);
        return send(frame);
    }};
    const window = {
        top: {} as unknown,
        webkit: {messageHandlers: {psibaseLocalNotice: handler}},
        psibaseNotifications: undefined as unknown as Bridge,
    };
    if (main) window.top = window;
    runInNewContext(source, {window, location: {origin: where}, navigator: {userActivation}, TextEncoder, DOMException});
    return {api: window.psibaseNotifications, userActivation, frames, ops: () => frames.map(f => f[16])};
}

test("only top-level Home can opt in, and only on user activation", async () => {
    const send = async () => "granted";
    assert.equal(mock(send, origin, false).api, undefined);
    assert.equal(mock(send, origin + ".evil").api, undefined);
    const {api, userActivation, ops} = mock(send);
    await assert.rejects(api.requestPermission(), {name: "NotAllowedError"});
    assert.deepEqual(ops(), []);
    userActivation.isActive = true;
    await Promise.all([api.requestPermission(), api.requestPermission()]);
    assert.deepEqual(ops(), [1]);
});

test("same pSSZ vector as the native receiver, UTF-8 limits before posting", async () => {
    const {api, frames, ops} = mock(async () => "granted");
    await assert.rejects(api.show("id", "é".repeat(51), "ok"));
    await assert.rejects(api.show("bad!", "ok", "ok"));
    await assert.rejects(api.show("id", "ok", "ok\n"));
    await assert.rejects(api.show("id", "ok", "a".repeat(301)));
    assert.deepEqual(ops(), []);
    await api.show("n_1", "Hi", "2 ✓", true);
    assert.deepEqual(ops(), [0, 2]);
    assert.deepEqual([...frames[1]], [...Array(16).fill(7), 2,1,30,0,0,0,33,0,0,0,35,0,0,0,...new TextEncoder().encode("n_1Hi2 ✓")]);
});

test("clear overtakes delayed checks, denial does not retry or prompt", async () => {
    const status = Promise.withResolvers<string>();
    const {api, ops} = mock(async f => f[16] === 0 ? status.promise : "");
    const first = api.show("n1", "Hi", "1");
    await Promise.resolve();
    const clear = api.clear("n1");
    status.resolve("denied");
    await Promise.all([first, clear]);
    await assert.rejects(api.show("n1", "Hi", "2"), {name: "NotAllowedError"});
    assert.deepEqual(ops(), [0, 3, 0]);
});

test("write in flight keeps only the newest update, while other IDs proceed", async () => {
    const pending = Promise.withResolvers<string>();
    const entered = Promise.withResolvers<void>();
    const {api, frames, ops} = mock(async frame => {
        if (frame[16] === 2 && frame.at(-1) === 49) {
            entered.resolve();
            return pending.promise;
        }
        return "granted";
    });
    const first = api.show("n1", "Hi", "1");
    await entered.promise;
    const stale = api.show("n1", "Hi", "2", true);
    const latest = api.show("n1", "Hi", "3", true);
    await api.show("n2", "Hi", "4");
    assert.deepEqual(ops(), [0, 2, 0, 2]);
    pending.resolve("");
    await Promise.all([first, stale, latest]);
    const sent = frames.filter(f => f[16] === 2);
    assert.deepEqual(sent.map(f => [f[17], String.fromCharCode(f.at(-1)!)]), [[0, "1"], [0, "4"], [1, "3"]]);
});

test("failed in-flight post cannot swallow a queued clear", async () => {
    const pending = Promise.withResolvers<string>();
    const entered = Promise.withResolvers<void>();
    const {api, ops} = mock(async frame => {
        if (frame[16] === 2) {
            entered.resolve();
            return pending.promise;
        }
        return "granted";
    });
    const first = api.show("n1", "Hi", "1");
    await entered.promise;
    const clear = api.clear("n1");
    pending.reject(new Error("offline"));
    await Promise.all([first, clear]);
    assert.deepEqual(ops(), [0, 2, 3]);
});

test("a burst during one permission check publishes only its latest count", async () => {
    const status = Promise.withResolvers<string>();
    const {api, frames, ops} = mock(async f => f[16] === 0 ? status.promise : "");
    const first = api.show("n1", "Hi", "1");
    await Promise.resolve();
    const updates = Array.from({length: 99}, (_, i) => api.show("n1", "Hi", String(i + 2), true));
    status.resolve("granted");
    await Promise.all([first, ...updates]);
    assert.deepEqual(ops(), [0, 2]);
    assert.equal(new TextDecoder().decode(frames[1].slice(34)), "100");
});
