import { readFileSync } from "node:fs";
import { beforeEach, describe, expect, it } from "vitest";

import { FakeHost, FakeKeys } from "./testing/fake-host";
import { CHUNK, cidText, fileCid, rawCid } from "@psibase/common-lib/cid";
import { DeviceStore, MemoryDir } from "./device-store";
import { type HostFile, HostStore, type KeptBlock, READ, SEALED_PART, SWEEP_AFTER_MS, SWEEP_EVERY_MS, readAddress, sweepCandidates, sweepDue } from "./host-store";
import { NotAllowed, Seam } from "./seam";
import { NameTaken, Transfers, alsoAt, freeName, memoryJournal, readBack } from "./transfer";
import { toHex as toHexOf } from "./hex";
import { StoreState, collect, pieces } from "./types";

const ROOT = "psinet.example";
const A = "psiber.psinet.example"; // a host of this network: asked directly
const B = "nordhost.example"; // an outside host: Home makes the request

const bytesOf = (size: number, seed = 1): Uint8Array => {
    const out = new Uint8Array(size);
    for (let i = 0; i < size; i++) out[i] = Math.imul(i + seed, 2654435761) >>> 24;
    return out;
};

type World = ReturnType<typeof world>;
const world = () => {
    let clock = 1_800_000_000_000;
    const now = () => clock;
    const a = new FakeHost(A, "psiber", "key-a", now);
    const b = new FakeHost(B, "nordhost", "key-b", now);
    const keys = new FakeKeys();
    keys.now = now;
    keys.registry.set(A, { account: "psiber", key: "key-a" });
    keys.registry.set(B, { account: "nordhost", key: "key-b" });
    const approved = new Set<string>();
    const seam = new Seam({
        root: ROOT,
        direct: (domain, request) => (domain === A ? a.transport(domain, request) : Promise.reject(new Error(`no host at ${domain}`))),
        viaHome: async (domain, request) => {
            if (!approved.has(domain)) throw new NotAllowed(domain, "not-approved", `Files may not contact ${domain}`);
            return b.transport(domain, request);
        },
        registered: async (domain) => keys.registry.has(domain),
    });
    const device = new DeviceStore(new MemoryDir(), now);
    const hostA = new HostStore(A, seam, keys, now);
    const hostB = new HostStore(B, seam, keys, now);
    const journal = memoryJournal();
    const transfers = new Transfers(() => [device, hostA, hostB], journal);
    return { a, b, keys, seam, approved, device, hostA, hostB, journal, transfers, tick: (ms: number) => (clock += ms) };
};

/** ANOTHER DEVICE of the same account: its own plugin (its own memory of the host's roots), its own store. */
const otherDevice = (w: World): HostStore => {
    const keys = new FakeKeys();
    keys.now = w.keys.now;
    keys.registry = w.keys.registry;
    return new HostStore(A, w.seam, keys);
};

let w: World;
beforeEach(() => {
    w = world();
});

describe("who may read a file, a statement, a relay", () => {
    it("is read by whoever its owner lets: anyone, anyone signed in, or a list; the owner alone until then", async () => {
        const file = bytesOf(2 * CHUNK + 5000);
        await w.device.put("clip.mp4", file.length, pieces(file));
        await w.device.put("note.txt", 20, pieces(bytesOf(20)));
        await w.transfers.copy(w.device, "clip.mp4", w.hostA, "clip.mp4", "ask", false);
        await w.transfers.copy(w.device, "note.txt", w.hostA, "note.txt", "ask", false);
        await w.transfers.copy(w.device, "clip.mp4", w.hostA, "sealed.mp4", "ask", true);
        // Nothing is anybody else's to read until its owner says so.
        expect(w.a.permitted.size).toBe(0);
        const id = await w.hostA.permit("clip.mp4", "public");
        // The id it is read by IS the file's content id; the host holds the block that names its three parts, and
        // the permission is that block's alone.
        expect(id).toBe(await fileCid(file));
        expect(w.a.blocks.has(id)).toBe(true);
        expect([...w.a.permitted]).toEqual([[id, { read: READ.public, readers: [] }]]);
        expect(readAddress(A, "alice", "ipfs", id, "video/mp4")).toBe(`https://x-files.${A}/v1/read/alice/ipfs/${id}?type=video%2Fmp4`);
        // A list of accounts, replaced whole; anyone signed in.
        await w.hostA.permit("clip.mp4", "list", ["bob", "carol"]);
        expect(w.a.permitted.get(id)).toEqual({ read: READ.list, readers: ["bob", "carol"] });
        await w.hostA.permit("clip.mp4", "signed-in");
        expect(w.a.permitted.get(id)).toEqual({ read: READ["signed-in"], readers: [] });
        // A file of one part is that part.
        const small = await w.hostA.permit("note.txt", "public");
        expect(small).toBe(await fileCid(bytesOf(20)));
        expect(w.a.permitted.size).toBe(2);
        // A SEALED FILE IS OPENED TO NOBODY ELSE: they could not open it, and its parts say nothing.
        await expect(w.hostA.permit("sealed.mp4", "public")).rejects.toMatchObject({ state: "sealed" });
        await expect(w.hostA.permit("sealed.mp4", "list", ["bob"])).rejects.toMatchObject({ state: "sealed" });
        await expect(w.hostA.permit("nothing.bin", "public")).rejects.toThrow(/is not at/);
        // Taken back: the owner alone. (The block that named the parts stays while the file is listed: it is the
        // owner's alone again, and goes when the file goes.)
        await w.hostA.permit("clip.mp4", "list");
        expect(w.a.permitted.has(id)).toBe(false);
        expect(w.a.blocks.has(id)).toBe(true);
        await w.hostA.permit("sealed.mp4", "list");
        // The file itself is still the account's.
        expect(await collect(w.hostA.get("clip.mp4"))).toEqual(file);
    });

    it("takes a month's statement only as the host's signed word, and a relay only as one a host may not have", async () => {
        await w.device.put("a.bin", 100, pieces(bytesOf(100)));
        await w.transfers.copy(w.device, "a.bin", w.hostA);
        w.a.charge = 42;
        expect(await w.hostA.statement()).toMatchObject({ state: "ok", period: 202612, closed: false, charge: 42 });
        expect(await w.hostA.statements()).toEqual([202611, 202612]);
        // Signed by another key than the one on chain: not shown as the host's word.
        w.a.signsWith = "somebody-else";
        await expect(w.hostA.statement()).rejects.toMatchObject({ state: "not-verified" });
        // A host without a relay is a host.
        expect(await w.hostA.ice()).toBeNull();
        w.a.relay = ["stun:turn.psiber.example:3478", "turn:turn.psiber.example:3478"];
        expect(await w.hostA.ice()).toMatchObject({ urls: w.a.relay, username: "1800003600:alice.ipfs", refreshMs: 600_000 });
    });
});

describe("a host", () => {
    it("is verified before anything is sent, and keeps a file as sealed parts it cannot read", async () => {
        const file = bytesOf(2 * CHUNK + 5000);
        const info = await w.hostA.put("video/holiday.mov", file.length, pieces(file, 300_000));
        expect(info).toMatchObject({ path: "video/holiday.mov", size: file.length, sealed: true, cid: await fileCid(file) });
        // The first three requests: the question, the statement, then the account's own root.
        expect(w.a.requests.slice(0, 3)).toEqual(["POST /challenge", "POST /session", "GET /root"]);
        expect(w.hostA.account).toBe("psiber");
        // Three parts (each a block of at most 1 MiB once sealed) and the list of files: four blocks.
        expect(w.a.blocks.size).toBe(Math.ceil(file.length / SEALED_PART) + 1);
        expect([...w.a.blocks.values()].every((b) => b.length <= CHUNK)).toBe(true);
        // The host holds nothing it can read: no run of the file's bytes is in any block.
        const probe = file.subarray(1000, 1032).join(",");
        expect([...w.a.blocks.values()].some((b) => b.join(",").includes(probe))).toBe(false);
        // It reads back as the file, and the list survives a new session on another "device".
        expect(await collect(w.hostA.get("video/holiday.mov"))).toEqual(file);
        const again = new HostStore(A, w.seam, w.keys);
        expect(await again.list()).toEqual([info]);
        expect((await readBack(again, "video/holiday.mov")).cid).toBe(info.cid);
        expect(await again.root()).toBe(await w.hostA.root());
        const stats = await w.hostA.stats();
        expect(stats).toMatchObject({ files: 1, quota: 1 << 30, price: "8000" });
        expect(stats.bytes).toBe(w.a.used);
    });

    it("can keep a file unsealed when the person says so, and says which is which", async () => {
        const file = bytesOf(5000);
        await w.hostA.put("press-kit.zip", file.length, pieces(file), { sealed: false });
        await w.hostA.put("passport.pdf", file.length, pieces(file));
        expect((await w.hostA.list()).map((f) => [f.path, f.sealed])).toEqual([
            ["passport.pdf", true],
            ["press-kit.zip", false],
        ]);
        // The same bytes, sealed and not: the same file by its id.
        const [sealed, open] = await w.hostA.list();
        expect(sealed.cid).toBe(open.cid);
    });

    it("gets nothing when the node at its domain is not the account the chain names, or holds another key", async () => {
        const file = bytesOf(100);
        w.a.account = "mallory"; // the node names another account
        await expect(w.hostA.put("a", 100, pieces(file))).rejects.toMatchObject({ state: "not-verified" });
        w.a.account = "psiber";
        w.a.key = "key-of-somebody-between";
        await expect(w.hostA.put("a", 100, pieces(file))).rejects.toMatchObject({ state: "not-verified" });
        // Only questions left the page: no statement, no token, no part.
        expect(w.a.requests.every((r) => r === "POST /challenge")).toBe(true);
        expect(w.keys.signed).toEqual([]);
        // A name the registry does not list is not even asked.
        const stranger = new HostStore("mallory.psinet.example", w.seam, w.keys);
        await expect(stranger.list()).rejects.toMatchObject({ reason: "not-a-host" });
    });

    it("is verified again for each new session", async () => {
        const file = bytesOf(100);
        await w.hostA.put("a", 100, pieces(file));
        const before = w.a.requests.filter((r) => r === "POST /challenge").length;
        w.tick(31 * 60 * 1000);
        expect(await collect(w.hostA.get("a"))).toEqual(file);
        expect(w.a.requests.filter((r) => r === "POST /challenge").length).toBe(before + 1);
        // And if the key on chain no longer matches then: nothing more is sent.
        w.tick(31 * 60 * 1000);
        w.a.key = "another";
        await expect(collect(w.hostA.get("a"))).rejects.toMatchObject({ state: "not-verified" });
    });

    it("says in a word when it is catching up, when the account has no key roots, when it is full", async () => {
        const file = bytesOf(100);
        w.a.state = "catching-up";
        await expect(w.hostA.list()).rejects.toMatchObject({ state: "catching-up" });
        w.a.state = "";
        w.keys.rooted = false;
        const rootless = await w.hostA.list().catch((e) => e);
        expect(rootless).toBeInstanceOf(StoreState);
        expect(rootless.state).toBe("no-roots");
        w.keys.rooted = true;
        w.a.quota = 50;
        await expect(w.hostA.put("a", 100, pieces(file))).rejects.toMatchObject({ state: "over-quota" });
        expect(w.a.blocks.size).toBe(0);
    });

    it("keeps nothing of a put that did not finish, and frees what a replaced or deleted file held", async () => {
        const file = bytesOf(3 * CHUNK);
        const cut = (async function* () {
            yield file.subarray(0, 2 * CHUNK);
            throw new Error("the connection went");
        })();
        await expect(w.hostA.put("big", file.length, cut)).rejects.toThrow("the connection went");
        expect(w.a.blocks.size).toBe(0);
        expect(await w.hostA.list()).toEqual([]);
        // The content id the caller expects is held to.
        await expect(w.hostA.put("big", 100, pieces(bytesOf(100)), { expect: "bafkreiaaaa" })).rejects.toThrow("is not the file");
        expect(w.a.blocks.size).toBe(0);
        await w.hostA.put("big", file.length, pieces(file));
        const first = w.a.blocks.size;
        await w.hostA.put("big", 10, pieces(bytesOf(10)));
        expect(w.a.blocks.size).toBe(2); // one part, one list
        expect(first).toBeGreaterThan(2);
        await w.hostA.delete("big");
        expect(w.a.blocks.size).toBe(1); // the (empty) list
        expect(await w.hostA.list()).toEqual([]);
    });

    it("does not hand out a part the host changed, nor take a root the host did not sign with its key", async () => {
        const file = bytesOf(5000);
        await w.hostA.put("a", file.length, pieces(file));
        const fresh = () => new HostStore(A, w.seam, w.keys);
        // A part swapped for other bytes under the same name.
        const list = await w.hostA.root();
        for (const [id] of w.a.blocks) if (id !== list) w.a.blocks.set(id, bytesOf(5016, 9));
        await expect(collect(fresh().get("a"))).rejects.toThrow("not the part that was asked for");
        // A root countersigned by another key.
        w.a.root!.countersigned = "somebody-else";
        await expect(fresh().list()).rejects.toMatchObject({ state: "not-verified" });
    });

    it("notices that the files changed on another device, reads them again and writes its own beside them", async () => {
        const other = otherDevice(w);
        await w.hostA.put("a", 10, pieces(bytesOf(10)));
        await other.list();
        await w.hostA.put("b", 10, pieces(bytesOf(10, 2)));
        const roots = () => w.a.requests.filter((r) => r.startsWith("POST /root")).length;
        const before = roots();
        await other.put("c", 10, pieces(bytesOf(10, 3)));
        // (One move refused, the list read again, one taken.)
        expect(roots() - before).toBe(2);
        expect((await new HostStore(A, w.seam, w.keys).list()).map((f) => f.path)).toEqual(["a", "b", "c"]);
        // IN ONE DEVICE (another tab: the same plugin) a store with an older picture is turned back before anything
        // is signed, reads again, and writes: no refused move reaches the host.
        const tab = new HostStore(A, w.seam, w.keys);
        await tab.list();
        await w.hostA.put("d", 10, pieces(bytesOf(10, 4)));
        const again = roots();
        await tab.put("e", 10, pieces(bytesOf(10, 5)));
        expect(roots() - again).toBe(1);
        expect((await otherDevice(w).list()).map((f) => f.path)).toEqual(["a", "b", "c", "d", "e"]);
        // Nothing is left at the host that the list does not name (the refused try's list was dropped once the
        // root had been read again): 5 parts and the list.
        expect(w.a.blocks.size).toBe(6);
    });

    it("asks the person, through the client, before a file stops being kept or is made public; and is not fooled by a host that goes back", async () => {
        const file = bytesOf(300, 7);
        await w.hostA.put("keep.txt", 300, pieces(file), { sealed: false });
        await w.hostA.put("gone.txt", 20, pieces(bytesOf(20, 8)));
        expect(w.keys.questions).toEqual([]);
        // The person says no: the file stays, nothing was signed, nothing was dropped.
        w.keys.answer = false;
        const [signed, blocks] = [w.keys.signed.length, w.a.blocks.size];
        await expect(w.hostA.delete("gone.txt")).rejects.toMatchObject({ state: "declined" });
        await expect(w.hostA.put("keep.txt", 5, pieces(bytesOf(5, 9)), { sealed: false })).rejects.toMatchObject({ state: "declined" });
        await expect(w.hostA.permit("keep.txt", "public")).rejects.toMatchObject({ state: "declined" });
        expect(w.keys.questions).toEqual([`Delete from ${A}? gone.txt`, `Replace at ${A}? keep.txt`, "Make keep.txt public? YOU PAY psiber for every read by anybody"]);
        // (The one thing signed: the order that dropped the part the refused replacement had just stored.)
        expect([w.keys.signed.slice(signed), w.a.blocks.size]).toEqual([[`drop 2 ${A}`], blocks]);
        expect((await otherDevice(w).list()).map((f) => [f.path, f.size])).toEqual([["gone.txt", 20], ["keep.txt", 300]]);
        // The person says yes.
        w.keys.answer = true;
        await w.hostA.permit("keep.txt", "public");
        await w.hostA.delete("gone.txt");
        expect((await otherDevice(w).list()).map((f) => f.path)).toEqual(["keep.txt"]);
        // A SESSION ALONE deletes nothing and permits nothing at the host: what a page holds is not enough.
        const token = (w.hostA as unknown as { token: string }).token;
        const part = [...w.a.blocks.keys()][0];
        expect((await w.a.transport(A, { method: "POST", path: `/delete/${part}`, token })).status).not.toBe(200);
        expect((await w.a.transport(A, { method: "POST", path: "/drop", token, body: new TextEncoder().encode(JSON.stringify({ drop: { sequence: 4, cids: [part] } })) })).status).toBe(400);
        expect(w.a.blocks.has(part)).toBe(true);
        // THE HOST GOES BACK (answers that the account keeps nothing): this device has seen its roots, and says so
        // instead of starting a second history.
        w.a.root = null;
        const fresh = new HostStore(A, w.seam, w.keys);
        await expect(fresh.list()).rejects.toMatchObject({ state: "went-back" });
        await expect(fresh.put("new.txt", 3, pieces(bytesOf(3)))).rejects.toMatchObject({ state: "went-back" });
    });
});

describe("the sweep of blocks no root names", () => {
    const HOUR = 3_600_000;
    /** A block put at the host as a device that then went away left it: stored, named by no list. */
    const stray = async (seed: number): Promise<string> => {
        const block = bytesOf(900 + seed, seed);
        const id = cidText(await rawCid(block));
        w.a.blocks.set(id, block);
        w.a.stored.set(id, w.keys.now());
        return id;
    };

    it("drops what a device that went away left, after 24 hours, by one signed drop; and nothing that is unnamed for a reason", async () => {
        const big = bytesOf(2 * CHUNK + 5);
        await w.hostA.put("big", big.length, pieces(big));
        await w.hostA.put("docs/small", 300, pieces(bytesOf(300, 7)));
        const named = w.a.blocks.size;
        const left = [await stray(1), await stray(2), await stray(3)];
        // INSIDE 24 HOURS NOTHING GOES: a writer stores a block first and names it afterwards.
        expect(await w.hostA.sweep()).toBe(0);
        w.tick(24 * HOUR);
        expect(await w.hostA.sweep()).toBe(0); // 24 hours exactly: MORE than 24 hours is the rule
        expect(w.a.blocks.size).toBe(named + 3);

        w.tick(HOUR);
        // Stored just now and not named yet; held by an outbox permission; let be read by others: all three stay.
        const waiting = await stray(4);
        const held = await stray(5);
        const open = await stray(6);
        const listed = await stray(7);
        for (const id of [held, open, listed]) w.a.stored.set(id, w.keys.now() - 100 * HOUR);
        w.a.held.add(held);
        w.a.permitted.set(open, { read: 2, readers: [] });
        w.a.permitted.set(listed, { read: 3, readers: ["bob", "carol"] });
        // (A leftover stored again is not new: the host keeps its first time.)
        await w.hostA.connect();
        w.a.page = 2; // the list comes by pages of two: the sweep reads every page
        const signed = w.keys.signed.length;
        expect(await w.hostA.sweep()).toBe(3);
        expect(w.keys.signed.slice(signed).filter((s) => s.startsWith("drop "))).toHaveLength(1);
        for (const id of left) expect(w.a.blocks.has(id)).toBe(false);
        for (const id of [waiting, held, open, listed]) expect(w.a.blocks.has(id)).toBe(true);
        expect(w.a.blocks.size).toBe(named + 4);
        // Every file is whole.
        expect(await collect(await w.hostA.get("big"))).toEqual(big);
        expect((await w.hostA.list()).map((f) => f.path)).toEqual(["big", "docs/small"]);
        // A second sweep finds nothing and signs nothing.
        const again = w.keys.signed.length;
        expect(await w.hostA.sweep()).toBe(0);
        expect(w.keys.signed.length).toBe(again);
        // However old, the held and the shared blocks stay; the one that was waiting goes once it is old.
        w.tick(1000 * HOUR);
        expect(await w.hostA.sweep()).toBe(1);
        expect(w.a.blocks.has(waiting)).toBe(false);
        expect([held, open, listed].every((id) => w.a.blocks.has(id))).toBe(true);
    });

    it("drops nothing when the root moved meanwhile, and takes it at the next sweep; another device's files are never swept", async () => {
        await w.hostA.put("mine", 500, pieces(bytesOf(500, 3)));
        const left = await stray(1);
        w.tick(30 * HOUR);
        // Another device writes a file while this one is reading the host's list: the root moves.
        const other = otherDevice(w);
        const reads = w.keys.keptBlocks.bind(w.keys);
        let moved = false;
        w.keys.keptBlocks = async (list) => {
            if (!moved) {
                moved = true;
                await other.put("theirs", 700, pieces(bytesOf(700, 9)));
            }
            return reads(list);
        };
        const before = w.a.blocks.size;
        expect(await w.hostA.sweep()).toBe(0);
        expect(moved).toBe(true);
        expect(w.a.blocks.has(left)).toBe(true);
        // (The other device's write added its part and its list, and dropped the list before.)
        expect(w.a.blocks.size).toBeGreaterThanOrEqual(before);
        // Read again: the leftover goes, and the other device's file, however old, is named and stays.
        w.tick(100 * HOUR);
        const swept = await w.hostA.sweep();
        expect(w.a.blocks.has(left)).toBe(false);
        expect(swept).toBeGreaterThanOrEqual(1);
        expect((await w.hostA.list()).map((f) => f.path)).toEqual(["mine", "theirs"]);
        expect(await collect(await other.get("theirs"))).toEqual(bytesOf(700, 9));
        expect(await collect(await w.hostA.get("mine"))).toEqual(bytesOf(500, 3));
        expect(await w.hostA.sweep()).toBe(0);
    });

    it("chooses by the same rule as the Rust library, and is due once a day", async () => {
        const NOW = 1_800_000_000_000;
        const id = async (n: number) => rawCid(new Uint8Array([n]));
        const block = async (n: number, storedMs: number, more: Partial<KeptBlock> = {}): Promise<KeptBlock> => ({ cid: await id(n), size: 10, read: 3, readers: 0, storedMs, held: false, ...more });
        const old = NOW - SWEEP_AFTER_MS - 1;
        const kept = [
            await block(1, old),
            await block(2, old), // named
            await block(3, NOW - SWEEP_AFTER_MS),
            await block(4, NOW - 1),
            await block(5, 0),
            await block(6, NOW + 5),
            await block(7, old, { held: true }),
            await block(8, old, { read: 2 }),
            await block(9, old, { read: 1 }),
            await block(10, old, { readers: 1 }),
            await block(11, 1),
        ];
        const named = new Set([cidText(await id(2))]);
        expect(sweepCandidates(kept, named, NOW).map(cidText)).toEqual([cidText(await id(1)), cidText(await id(11))]);
        expect(sweepCandidates(kept, named, 0)).toEqual([]);
        expect([sweepDue(0, NOW), sweepDue(NOW, NOW + SWEEP_EVERY_MS), sweepDue(NOW + 5, NOW), sweepDue(NOW, NOW), sweepDue(NOW, NOW + SWEEP_EVERY_MS - 1)]).toEqual([true, true, true, false, false]);
    });
});

describe("this device", () => {
    it("keeps files, reads them back checked, and counts what it holds", async () => {
        const file = bytesOf(CHUNK + 7);
        const info = await w.device.put("notes/a.bin", file.length, pieces(file, 1000));
        expect(info).toMatchObject({ size: file.length, sealed: false, cid: await fileCid(file) });
        expect(await collect(w.device.get("notes/a.bin"))).toEqual(file);
        expect(await w.device.stat("nothing")).toBeNull();
        await w.device.put("empty", 0, pieces(new Uint8Array()));
        expect((await w.device.list()).map((f) => f.path)).toEqual(["empty", "notes/a.bin"]);
        expect(await w.device.stats()).toMatchObject({ bytes: file.length, files: 2 });
        await expect(w.device.put("../x", 1, pieces(bytesOf(1)))).rejects.toThrow("not a path");
        await expect(w.device.put("short", 10, pieces(bytesOf(4)))).rejects.toThrow("4 bytes came, not 10");
        await w.device.delete("notes/a.bin");
        expect(await w.device.stat("notes/a.bin")).toBeNull();
    });
    it("does not hand out a file the device damaged", async () => {
        const dir = new MemoryDir();
        const device = new DeviceStore(dir);
        await device.put("a", 100, pieces(bytesOf(100)));
        for (const [name, bytes] of dir.files) if (name !== "index.json") bytes[5] ^= 1;
        await expect(collect(device.get("a"))).rejects.toThrow("damaged");
    });
});

describe("copying and moving", () => {
    const file = bytesOf(CHUNK + 4321);

    it("copies device to host sealed, host to device, and both ends are the same file by its id", async () => {
        await w.device.put("holiday.mov", file.length, pieces(file));
        const up = await w.transfers.copy(w.device, "holiday.mov", w.hostA);
        expect(up).toMatchObject({ phase: "done", cid: await fileCid(file) });
        expect((await w.hostA.stat("holiday.mov"))?.sealed).toBe(true);
        await w.device.delete("holiday.mov");
        const down = await w.transfers.copy(w.hostA, "holiday.mov", w.device);
        expect(down.cid).toBe(up.cid);
        expect(await collect(w.device.get("holiday.mov"))).toEqual(file);
        // "also kept at": the same content id elsewhere.
        const lists = [
            { store: w.device, files: await w.device.list() },
            { store: w.hostA, files: await w.hostA.list() },
        ];
        expect(alsoAt(lists, w.hostA.id, up.cid)).toEqual(["local"]);
        expect(alsoAt(lists, w.device.id, up.cid)).toEqual([A]);
        expect(alsoAt(lists, w.device.id, "bafkother")).toEqual([]);
    });

    it("moves host to host: copy, read back whole, and only then delete where it was", async () => {
        w.approved.add(B);
        await w.hostA.put("holiday.mov", file.length, pieces(file));
        const moved = await w.transfers.move(w.hostA, "holiday.mov", w.hostB);
        expect(moved.phase).toBe("done");
        expect(await w.hostA.stat("holiday.mov")).toBeNull();
        expect(await collect(w.hostB.get("holiday.mov"))).toEqual(file);
        // The outside host was reached only through Home; the host of this network only directly.
        expect(new Set(w.seam.sent.filter((s) => s.domain === B).map((s) => s.how))).toEqual(new Set(["home"]));
        expect(new Set(w.seam.sent.filter((s) => s.domain === A).map((s) => s.how))).toEqual(new Set(["direct"]));
        // A's parts are gone: only its (empty) list is left.
        expect(w.a.blocks.size).toBe(1);
    });

    it("does not reach an outside host the person has not approved, and deletes nothing", async () => {
        await w.hostA.put("holiday.mov", file.length, pieces(file));
        const refused = await w.transfers.move(w.hostA, "holiday.mov", w.hostB).catch((e) => e);
        expect(refused).toBeInstanceOf(NotAllowed);
        expect(refused.reason).toBe("not-approved");
        expect(w.b.requests).toEqual([]);
        expect(await w.hostA.stat("holiday.mov")).not.toBeNull();
    });

    it("deletes nothing when what arrived does not read back as the file", async () => {
        w.approved.add(B);
        await w.hostA.put("holiday.mov", file.length, pieces(file));
        // B stores what it is given, then loses a part before it is read back.
        const real = w.b.transport;
        let armed = false;
        w.b.transport = async (domain, request) => {
            if (armed && request.method === "GET" && request.path.startsWith("/block/") && w.b.blocks.get(request.path.slice(7))!.length > 100000) return { status: 404, state: "", body: new Uint8Array() };
            return real(domain, request);
        };
        const job = await w.transfers.copy(w.hostA, "holiday.mov", w.hostB);
        armed = true;
        const moving = { ...job, kind: "move" as const, phase: "verifying" };
        await expect(w.transfers.run(moving)).rejects.toThrow();
        expect(await w.hostA.stat("holiday.mov")).not.toBeNull();
        expect(w.journal.jobs.find((j) => j.id === job.id)?.phase).toBe("verifying");
    });

    it("picks a cut-off move up where it was: no second copy of what was verified, and the delete that was due", async () => {
        await w.device.put("a.bin", file.length, pieces(file));
        // Cut off while copying: the host goes away after the first part.
        const real = w.a.transport;
        let parts = 0;
        w.a.transport = async (domain, request) => {
            if (request.method === "POST" && request.path.startsWith("/block/") && ++parts === 2) throw new Error("offline");
            return real(domain, request);
        };
        await expect(w.transfers.move(w.device, "a.bin", w.hostA)).rejects.toThrow("offline");
        expect(w.transfers.pending().map((j) => [j.phase, j.error])).toEqual([["copying", "offline"]]);
        expect(await w.device.stat("a.bin")).not.toBeNull();
        // THE CUT IS GONE ON FROM: the journal names the sealed key and the two parts begun (the second was written
        // down before it was sent), and the part that arrived is still at the host.
        const cut = w.transfers.pending()[0].resume!;
        expect([cut.sealedKey.length > 0, cut.parts.length, w.a.blocks.size]).toEqual([true, 2, 1]);
        const sentBefore = w.a.requests.filter((r) => r.startsWith("POST /block")).length;
        // The page comes back (a new Transfers over the same journal) and continues.
        w.a.transport = real;
        const later = new Transfers(() => [w.device, w.hostA, w.hostB], w.journal);
        const done = await later.resume();
        expect(done.map((j) => j.phase)).toEqual(["done"]);
        expect(await w.device.stat("a.bin")).toBeNull();
        expect(await collect(w.hostA.get("a.bin"))).toEqual(file);
        // Nothing of the cut-off try is left over at the host: the file's parts and the list.
        expect(w.a.blocks.size).toBe(Math.ceil(file.length / SEALED_PART) + 1);
        // NO PART WAS SENT TWICE: going on sent the parts that were missing and the list, not the one that had arrived.
        expect(w.a.requests.filter((r) => r.startsWith("POST /block")).length - sentBefore).toBe(Math.ceil(file.length / SEALED_PART) - 1 + 1);
        expect(done[0].resume).toBeUndefined();
        // Cut off after the copy was verified: only the delete is done, nothing is sent again.
        await w.hostA.put("b.bin", 100, pieces(bytesOf(100)));
        await w.device.put("b.bin", 100, pieces(bytesOf(100)));
        w.journal.save([{ id: "x", kind: "move", from: "device", to: `host:${A}`, path: "b.bin", toPath: "b.bin", phase: "deleting", size: 100, cid: await fileCid(bytesOf(100)), sealed: true, error: "" }]);
        const posts = w.a.requests.filter((r) => r.startsWith("POST /block")).length;
        await later.resume();
        expect(w.a.requests.filter((r) => r.startsWith("POST /block")).length).toBe(posts);
        expect(await w.device.stat("b.bin")).toBeNull();
        later.tidy();
        expect(w.journal.jobs).toEqual([]);
    });

    it("asks about a name that is taken by another file, and knows the same file when it sees it", async () => {
        await w.device.put("a.txt", 100, pieces(bytesOf(100)));
        await w.hostA.put("a.txt", 100, pieces(bytesOf(100, 7)));
        const taken = await w.transfers.copy(w.device, "a.txt", w.hostA).catch((e) => e);
        expect(taken).toBeInstanceOf(NameTaken);
        expect((await w.transfers.copy(w.device, "a.txt", w.hostA, "a.txt", "skip")).phase).toBe("skipped");
        const both = await w.transfers.copy(w.device, "a.txt", w.hostA, "a.txt", "keep-both");
        expect(both.toPath).toBe("a (2).txt");
        expect(await freeName(w.hostA, "a.txt")).toBe("a (3).txt");
        expect(await freeName(w.hostA, "folder/none")).toBe("folder/none (2)");
        await w.transfers.copy(w.device, "a.txt", w.hostA, "a.txt", "replace");
        expect((await w.hostA.stat("a.txt"))?.cid).toBe(await fileCid(bytesOf(100)));
        // The same file is already there: nothing is sent, and a move just verifies and deletes.
        const posts = w.a.requests.filter((r) => r.startsWith("POST /block")).length;
        expect((await w.transfers.copy(w.device, "a.txt", w.hostA)).phase).toBe("done");
        expect((await w.transfers.move(w.device, "a.txt", w.hostA)).phase).toBe("done");
        expect(w.a.requests.filter((r) => r.startsWith("POST /block")).length).toBe(posts);
        expect(await w.device.stat("a.txt")).toBeNull();
    });

    it("shows the account at a host in every app, whichever app asks", async () => {
        const w = await world();
        const use = await w.hostA.accountUse();
        expect(use.apps.map((a) => a.app)).toEqual(["ipfs", "chat"]);
        expect(use.apps[1].relayBytes).toBe(4096);
        expect(BigInt(use.left)).toBe(500n + 20000n - BigInt(use.owed));
        expect([use.balance, use.grace, use.unlimited]).toEqual(["500", "20000", false]);
    });

    it("begins again when the file changed since the cut, and takes a cancelled upload's parts away", async () => {
        const w = world();
        const file = bytesOf(3 * SEALED_PART + 10);
        const cutAt = async (name: string, bytes: Uint8Array) => {
            await w.device.put(name, bytes.length, pieces(bytes));
            const real = w.a.transport;
            let parts = 0;
            w.a.transport = async (domain, request) => {
                if (request.method === "POST" && request.path.startsWith("/block/") && ++parts === 3) throw new Error("offline");
                return real(domain, request);
            };
            await expect(w.transfers.copy(w.device, name, w.hostA)).rejects.toThrow("offline");
            w.a.transport = real;
        };
        await cutAt("c.bin", file);
        expect(w.a.blocks.size).toBe(2);
        // The file on the device is replaced by another: the old key seals nothing of it, the old parts are gone,
        // and the next try stores the new file whole under a new key.
        const other = bytesOf(3 * SEALED_PART + 10).map((b, i) => (i === 5 ? b ^ 1 : b));
        await w.device.put("c.bin", other.length, pieces(other));
        const job = w.transfers.pending()[0];
        const oldKey = job.resume!.sealedKey;
        job.cid = "";
        await expect(w.transfers.run(job)).rejects.toThrow("changed");
        expect([w.a.blocks.size, w.transfers.pending()[0].resume]).toEqual([0, undefined]);
        expect((await w.transfers.run(w.transfers.pending()[0])).phase).toBe("done");
        expect(await collect(w.hostA.get("c.bin"))).toEqual(other);
        expect(toHexOf((await (w.hostA as unknown as { tree(): Promise<{ path: string; sealedKey: Uint8Array }[]> }).tree()).find((f) => f.path === "c.bin")!.sealedKey)).not.toBe(oldKey);
        // A cut-off upload that is cancelled: its parts are taken away at the host, the job forgotten.
        const before = w.a.blocks.size;
        await cutAt("d.bin", bytesOf(3 * SEALED_PART + 77));
        expect(w.a.blocks.size).toBe(before + 2);
        await w.transfers.cancel(w.transfers.pending()[0].id);
        expect([w.a.blocks.size, w.transfers.pending().length]).toEqual([before, 0]);
    }, 20_000);

    it("two devices write at one host at once: per path the last writer holds, nothing else is lost", async () => {
        const w = world();
        // A second device of the same account: its own store over the same host, with its own picture of the list.
        const other = otherDevice(w);
        await w.hostA.put("shared.txt", 3, pieces(bytesOf(3)));
        expect((await other.list()).map((f) => f.path)).toEqual(["shared.txt"]);
        // Both write while each holds the list it read: different paths, and the same path.
        await w.hostA.put("from-a.bin", 500, pieces(bytesOf(500, 2)));
        await other.put("from-b.bin", 700, pieces(bytesOf(700, 3)));
        await w.hostA.put("shared.txt", 40, pieces(bytesOf(40, 4)));
        await other.put("shared.txt", 50, pieces(bytesOf(50, 5)));
        await w.hostA.delete("from-a.bin");
        const third = new HostStore(A, w.seam, w.keys);
        expect((await third.list()).map((f) => [f.path, f.size])).toEqual([["from-b.bin", 700], ["shared.txt", 50]]);
        expect(await collect(third.get("shared.txt"))).toEqual(bytesOf(50, 5));
        // Nothing is left at the host that the list does not name: 2 files' parts and the list.
        expect(w.a.blocks.size).toBe(3);
        // At the same moment (neither has finished when the other begins): both land.
        await Promise.all([w.hostA.put("x.bin", 10, pieces(bytesOf(10, 6))), other.put("y.bin", 10, pieces(bytesOf(10, 7))), third.put("z.bin", 10, pieces(bytesOf(10, 8)))]);
        expect((await new HostStore(A, w.seam, w.keys).list()).map((f) => f.path)).toEqual(["from-b.bin", "shared.txt", "x.bin", "y.bin", "z.bin"]);
        // Two writes begun together in ONE store (and a third in another): the second does not write over the first.
        await Promise.all([other.put("p.bin", 10, pieces(bytesOf(10, 9))), other.put("q.bin", 10, pieces(bytesOf(10, 10))), w.hostA.put("r.bin", 10, pieces(bytesOf(10, 11)))]);
        expect((await new HostStore(A, w.seam, w.keys).list()).map((f) => f.path)).toEqual(["from-b.bin", "p.bin", "q.bin", "r.bin", "shared.txt", "x.bin", "y.bin", "z.bin"]);
    });

    it("writes the blocks the vectors name and reads what the Rust store writes (../vectors/files-v1.json)", async () => {
        // The Rust store's test (client/tests/files.rs) is held to the same file: a block has the id the vector
        // names only if it is byte for byte the block the other store wrote.
        const vectors = JSON.parse(readFileSync(new URL("../../vectors/files-v1.json", import.meta.url), "utf8")) as { key: string; cases: { name: string; size: number; seed: number; part: number; cid: string; parts: string[] }[] };
        const key = Uint8Array.from(vectors.key.match(/../g)!.map((h) => parseInt(h, 16)));
        const w = world();
        w.keys.sealKeys = async () => [{ key, sealed: new Uint8Array([7]) }];
        w.keys.openKeys = async (sealed) => sealed.map(() => key);
        const filesOf = (store: HostStore) => (store as unknown as { tree(): Promise<HostFile[]> }).tree();
        for (const c of vectors.cases) {
            const bytes = bytesOf(c.size, c.seed);
            const path = `v/${c.name}`;
            if (c.part === 0 || c.part === CHUNK) {
                // What this store's own writer writes.
                await w.hostA.put(path, c.size, pieces(bytes), { sealed: c.part > 0 });
            } else {
                // As the Rust store writes it (parts of less than 1 MiB): sealed here the same way, put at the host, named.
                const aes = await crypto.subtle.importKey("raw", key as BufferSource, "AES-GCM", false, ["encrypt"]);
                const parts: Uint8Array[] = [];
                for (let index = 0, at = 0; at < c.size; index++, at += c.part - 16) {
                    const iv = new Uint8Array(12);
                    new DataView(iv.buffer).setUint32(8, index);
                    const block = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: new TextEncoder().encode("x-files.part.v1") }, aes, bytes.subarray(at, Math.min(c.size, at + c.part - 16)) as BufferSource));
                    const cid = await rawCid(block);
                    w.a.blocks.set(cidText(cid), block);
                    parts.push(cid);
                }
                const file: HostFile = { path, size: c.size, cid: await fileCid(bytes), sealedKey: new Uint8Array([7]), parts, time: 1 };
                await (w.hostA as unknown as { change(path: string, file: HostFile): Promise<void> }).change(path, file);
            }
            const file = (await filesOf(w.hostA)).find((f) => f.path === path)!;
            expect([c.name, file.cid, file.parts.map(cidText)]).toEqual([c.name, c.cid, c.parts]);
            // Read by another device, whole and across a part's edge, whatever the size of the writer's parts.
            const other = new HostStore(A, w.seam, w.keys);
            expect(await fileCid(await collect(other.get(path)))).toBe(c.cid);
            const edge = c.part > 0 ? c.part - 16 : CHUNK;
            const [from, to] = [Math.min(Math.max(0, edge - 100), c.size - 1), Math.min(edge + 4000, c.size - 1)];
            expect(await other.read(path, from, to)).toEqual(bytes.subarray(from, to + 1));
        }
    });

    it("reads a part of the account's own sealed file: only the parts that hold it", async () => {
        const w = world();
        const file = bytesOf(2 * SEALED_PART + 999, 9);
        await w.hostA.put("big.bin", file.length, pieces(file));
        const gets = () => w.a.requests.filter((r) => r.startsWith("GET /block")).length;
        const before = gets();
        const [from, to] = [SEALED_PART - 5, SEALED_PART + 20];
        expect(await w.hostA.read("big.bin", from, to)).toEqual(file.subarray(from, to + 1));
        expect(gets() - before).toBe(3); // one byte of the first part (how long a part is), then the two parts that hold the bytes
        expect(await w.hostA.read("big.bin", file.length - 3, file.length + 100)).toEqual(file.subarray(file.length - 3));
    });
});
