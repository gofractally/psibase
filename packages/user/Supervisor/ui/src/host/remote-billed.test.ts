// @vitest-environment node
// A BLOCK'S BILLS FROM THE HOST TO ITS FRAMES (remote.ts, the `billed` message): what a host of this context hears of
// its user's bills is posted to every frame on it, and a frame hands what it is posted to its log. What is heard is
// billed-tap.test.ts; what the log does with it is signed-billed.test.ts.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import * as psio from "../../../../../../external/psio/js/src/index";
import { type BilledGroup, billedListeners, handBilled, sayBilled, setBilledEar } from "./billed";
import { BILLED_TYPE, tapBilled } from "./billed-tap";
import type { ClientHost } from "./host";
import { type FromHost, type Port, type ToHost, memoryPorts, remoteHost, serveHost } from "./remote";
import { billedHeld, forgetBilled, heardBilled, noteSending } from "./signed-log";

const BILL = { cpuNs: "1234567", netBytes: "612", diskAdded: "300", diskRemoved: "0", cost: "42" };
const turns = () => new Promise((r) => setTimeout(r, 5));
const hello = (user: string, lock: string): Extract<ToHost, { t: "hello" }> => ({ t: "hello", user, token: "t", chain: "c", siblingTemplate: "https://x-app-placeholder.example/", lock });

/** Every frame of a test, by its lock: gone when the test is over, so that no host of it listens on. */
const leaving: Map<string, () => void>[] = [];
/** A host of this context and the frames on it. Each frame's port says what it was posted of bills. */
const setup = () => {
    const gone = new Map<string, () => void>();
    leaving.push(gone);
    const connect = serveHost(
        async () => ({ attach: () => undefined, detach: () => undefined, notBelow: () => undefined, renewed: () => undefined, settled: async () => undefined, end: () => undefined }) as unknown as ClientHost,
        (lock, run) => void gone.set(lock, run),
        { now: () => 0, setTimeout: () => undefined },
    );
    const frame = (greeting: Extract<ToHost, { t: "hello" }>) => {
        const ports = memoryPorts();
        const posted: FromHost[] = [];
        const host: Port<ToHost, FromHost> = { post: (m) => (m.t === "billed" && posted.push(m), ports.host.post(m)), onMessage: ports.host.onMessage };
        connect(host);
        const refused: string[] = [];
        remoteHost(ports.frame, greeting, async () => ({ id: "tx" }), async () => undefined, (r) => void refused.push(r));
        return { posted, refused };
    };
    return { frame, gone };
};

/** What this context's log was handed, in place of the log's own ear. */
let handed: unknown[] = [];
beforeEach(() => {
    handed = [];
    setBilledEar((said) => void handed.push(said));
    forgetBilled();
});
afterEach(() => {
    for (const gone of leaving.splice(0)) for (const run of gone.values()) run();
    setBilledEar(heardBilled);
    vi.restoreAllMocks();
});

describe("what a host hears of its user's bills", () => {
    it("IS POSTED TO EVERY FRAME ON IT, as it was said and nothing more; and each frame hands it to its log as it came", async () => {
        const s = setup();
        const [a, b] = [s.frame(hello("alice", "la")), s.frame(hello("alice", "lb"))];
        await turns();
        const one: BilledGroup = { account: "alice", block: 379, count: 1, bill: BILL };
        sayBilled(one);
        sayBilled({ account: "alice", block: 380, count: 3 });
        await turns();
        const messages = [
            { t: "billed", ...one },
            { t: "billed", account: "alice", block: 380, count: 3 },
        ];
        expect(a.posted).toEqual(messages);
        expect(b.posted).toEqual(messages);
        expect(handed).toEqual([...messages, ...messages].sort((x, y) => x.block - y.block));
    });
    it("ANOTHER ACCOUNT'S BILLS are posted to nobody: a host's frames are its user's", async () => {
        const s = setup();
        const a = s.frame(hello("alice", "la"));
        await turns();
        sayBilled({ account: "bob", block: 379, count: 1, bill: BILL });
        sayBilled({ account: "alice+1", block: 379, count: 1, bill: BILL });
        await turns();
        expect([a.posted, handed]).toEqual([[], []]);
    });
    it("TWO HOSTS IN ONE CONTEXT (a browser with no shared worker: a host for each account, in the frame): each posts its own user's", async () => {
        const [alice, bob] = [setup(), setup()];
        const a = alice.frame(hello("alice", "la"));
        const b = bob.frame(hello("bob", "lb"));
        await turns();
        sayBilled({ account: "bob", block: 379, count: 2 });
        await turns();
        expect([a.posted, b.posted]).toEqual([[], [{ t: "billed", account: "bob", block: 379, count: 2 }]]);
    });
    it("a frame the host refused (another account's) is posted nothing; and one that is gone is posted nothing more", async () => {
        const s = setup();
        const a = s.frame(hello("alice", "la"));
        const stranger = s.frame(hello("bob", "lb"));
        const c = s.frame(hello("alice", "lc"));
        await turns();
        expect(stranger.refused).toHaveLength(1);
        s.gone.get("la")!();
        sayBilled({ account: "alice", block: 379, count: 2 });
        sayBilled({ account: "bob", block: 379, count: 2 });
        await turns();
        expect([a.posted, stranger.posted, c.posted.length]).toEqual([[], [], 1]);
    });
    it("A HOST LISTENS ONLY WHILE A FRAME IS ON IT: not before its first, not after its last (nothing of a host that ended is kept); a frame that comes then is posted to again, once", async () => {
        const s = setup();
        expect(billedListeners()).toBe(0);
        sayBilled({ account: "alice", block: 1, count: 2 });
        const a = s.frame(hello("alice", "la"));
        // (One that has not said who it is, and one the host refused, are not frames on it.)
        const stranger = s.frame(hello("bob", "lx"));
        await turns();
        expect(billedListeners()).toBe(1);
        sayBilled({ account: "alice", block: 2, count: 2 });
        s.gone.get("la")!();
        expect(billedListeners()).toBe(0);
        sayBilled({ account: "alice", block: 3, count: 2 });
        const b = s.frame(hello("alice", "lb"));
        const c = s.frame(hello("alice", "lc"));
        await turns();
        expect(billedListeners()).toBe(1);
        sayBilled({ account: "alice", block: 4, count: 2 });
        s.gone.get("lb")!();
        expect(billedListeners()).toBe(1);
        s.gone.get("lc")!();
        expect(billedListeners()).toBe(0);
        await turns();
        const blocks = (posted: FromHost[]) => posted.map((m) => m.t === "billed" && m.block);
        expect([blocks(a.posted), blocks(b.posted), blocks(c.posted), blocks(stranger.posted)]).toEqual([[2], [4], [4], []]);
    });
});

describe("what a frame is handed", () => {
    it("goes to this context's ear as it came; with no ear nothing happens; and an ear's fault is not the frame's", () => {
        const said = vi.spyOn(console, "error").mockImplementation(() => undefined);
        handBilled({ anything: 1 });
        expect(handed).toEqual([{ anything: 1 }]);
        setBilledEar(undefined);
        expect(() => handBilled({ anything: 2 })).not.toThrow();
        expect(said).not.toHaveBeenCalled();
        setBilledEar(() => {
            throw new Error("an ear of its own mind");
        });
        expect(() => handBilled({ anything: 3 })).not.toThrow();
        expect(said).toHaveBeenCalledTimes(1);
        expect(handed).toHaveLength(1);
    });
});

describe("from the node's event to the log of the frame that sent", () => {
    const { record, field, bytes, u64 } = psio;
    const UiEventBody = record("UiEventBody", { service: u64, type: u64, data: field(bytes, { max: 2048 }) });
    /** A `Billed` of alice: 201 bytes, the time it ran (at 17) and the cost (at 57) given. */
    const billedBody = (cpuNs: bigint, cost: bigint) => {
        const data = new Uint8Array(201);
        const view = new DataView(data.buffer);
        view.setBigUint64(0, accountNumber("alice"), true);
        view.setBigUint64(17, cpuNs, true);
        view.setBigInt64(57, cost, true);
        return UiEventBody.encodeChecked({ service: accountNumber("vserver"), type: BILLED_TYPE, data });
    };
    it("THE LOG IS THIS CONTEXT'S EAR FROM THE MOMENT IT IS LOADED, and a context that never loaded it has none", async () => {
        vi.resetModules();
        const fresh = await import("./billed");
        const said = { account: "alice", block: 7, count: 2 };
        // (Nobody set an ear in this new context: what is handed goes nowhere.)
        fresh.handBilled(said);
        const log = await import("./signed-log");
        vi.stubGlobal("localStorage", { length: 0, key: () => null, getItem: () => null, setItem: () => undefined, removeItem: () => undefined });
        try {
            log.setFold(undefined);
            log.noteSending(Uint8Array.of(1, 2, 3), { path: "plugin" });
            expect(log.billedHeld()).toEqual([]);
            fresh.handBilled(said);
            expect(log.billedHeld()).toEqual([said]);
        } finally {
            vi.unstubAllGlobals();
            vi.resetModules();
        }
    });
    it("FROM THE EVENT TO THE LOG: a frame that sent something holds the bill its host heard; one that sent nothing holds none", async () => {
        // (The log's own ear, as it is outside this file's tests: `afterEach` puts back the same.)
        setBilledEar(heardBilled);
        const storage = new Map<string, string>();
        vi.stubGlobal("localStorage", { get length() { return storage.size; }, key: (i: number) => [...storage.keys()][i] ?? null, getItem: (k: string) => storage.get(k) ?? null, setItem: (k: string, v: string) => void storage.set(k, v), removeItem: (k: string) => void storage.delete(k) });
        try {
            const s = setup();
            s.frame(hello("alice", "la"));
            await turns();
            tapBilled("vserver", 379, [billedBody(5n, -3n)]);
            await turns();
            expect(billedHeld()).toEqual([]);

            noteSending(Uint8Array.of(1, 2, 3), { path: "plugin" });
            tapBilled("vserver", 380, [billedBody(5n, -3n)]);
            await turns();
            expect(billedHeld()).toEqual([{ account: "alice", block: 380, count: 1, bill: { cpuNs: "5", netBytes: "0", diskAdded: "0", diskRemoved: "0", cost: "-3" } }]);
        } finally {
            vi.unstubAllGlobals();
        }
    });
});
