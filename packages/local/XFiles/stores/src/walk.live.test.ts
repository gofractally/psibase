// A WALK AGAINST TWO RUNNING HOSTS, without a browser. Skipped unless
// XFILES_WALK is set (it needs a chain, two nodes with x-files, and the key
// helper): see `packages/local/XFiles/XFILES.md`, "Trying it".
//
// What is real here: both x-files nodes, the chain's registry, every
// signature and seal (the helper is the wire crate's own functions, with the
// account's keys from a seed), this library. What stands in: the vault (the
// helper), and Home (a function that lets an approved domain through).
import { type ChildProcessWithoutNullStreams, execFileSync, spawn } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { createInterface } from "node:readline";
import { describe, expect, it } from "vitest";

import { cidFromText, fileCid, rawCid } from "@psibase/common-lib/cid";
import { DeviceStore, MemoryDir } from "./device-store";
import { type HostFile, type HostKeys, HostStore, type Opening, SEALED_PART, type Seen, type Statement } from "./host-store";
import { measure, quality } from "./ping";
import { type HostAnswer, type HostRequest, NotAllowed, Seam, type Transport, directTransport } from "./seam";
import { Transfers, alsoAt, memoryJournal, readBack } from "./transfer";
import { type PutResume, collect, pieces } from "./types";

const env = process.env;
const live = !!env.XFILES_WALK;
// (Over https: the nodes' certificates are of a development CA the runner names in NODE_EXTRA_CA_CERTS.)
const SCHEME = env.WALK_SCHEME ?? "https:";
const ROOT = env.WALK_ROOT ?? "psihosts.lvh.me";
const PORT = env.WALK_PORT ?? "8840";
const OUTSIDE = env.WALK_OUTSIDE ?? "hostb.lvh.me";
const OUTSIDE_PORT = env.WALK_OUTSIDE_PORT ?? "8841";
/** The outside node's own socket, for its owner's doors (the relay's part of the walk); none: that part is left out. */
const OUTSIDE_SOCKET = env.WALK_OUTSIDE_SOCKET ?? "";
const owner = (door: string, body: object) =>
    JSON.parse(execFileSync("curl", ["-s", "-m", "10", "--unix-socket", OUTSIDE_SOCKET, "-H", `Host: x-files.${OUTSIDE}:${OUTSIDE_PORT}`, "-H", "Content-Type: application/json", "--data-binary", JSON.stringify(body), `http://localhost${door}`], { encoding: "utf8" })) as Record<string, unknown>;
/** What the command-line tool is given (WALK_PSIBASE may be a wrapper that reaches the node by its socket). */
const API = env.WALK_API ?? `${SCHEME}//${ROOT}:${PORT}/`;

const hex = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");
const unhex = (text: string) => new Uint8Array(Buffer.from(text.toLowerCase(), "hex"));

const query = async (text: string) => {
    const answer = await fetch(`${SCHEME}//hosts.${ROOT}:${PORT}/graphql`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ query: text }) });
    return ((await answer.json()) as { data: Record<string, unknown> }).data;
};

class Helper {
    private child: ChildProcessWithoutNullStreams;
    private waiting: ((line: string) => void)[] = [];
    private gone = "";
    constructor(seed: string, chain: string, account: string) {
        this.child = spawn(env.WALK_KEYS!, [seed, chain, account, "ipfs"]);
        createInterface({ input: this.child.stdout }).on("line", (line) => this.waiting.shift()?.(line));
        // A helper that stops answers every question still open, and says why.
        let said = "";
        this.child.stderr.on("data", (chunk: Buffer) => (said += chunk.toString()));
        this.child.on("close", (code) => {
            const line = JSON.stringify({ error: `the key helper stopped (${code}): ${said.trim().slice(-400)}` });
            for (const waiting of this.waiting.splice(0)) waiting(line);
            this.gone = line;
        });
    }
    ask<T>(command: object): Promise<T> {
        return new Promise((resolve, reject) => {
            this.waiting.push((line) => {
                const got = JSON.parse(line);
                if (got && got.error) reject(new Error(got.error));
                else resolve(got as T);
            });
            if (this.gone) return reject(new Error((JSON.parse(this.gone) as { error: string }).error));
            this.child.stdin.write(`${JSON.stringify(command)}\n`);
        });
    }
    stop() {
        this.child.kill();
    }
}

const keysOf = (helper: Helper): HostKeys => ({
    app: "ipfs",
    async hello(domain) {
        return unhex((await helper.ask<{ body: string }>({ do: "hello", domain })).body);
    },
    async open(domain, answer): Promise<Opening> {
        // THE CHAIN'S WORD, through this network's own node: the row of the account the node names.
        const { account } = await helper.ask<{ account: string }>({ do: "claimed", answer: hex(answer) });
        const row = /^[a-z0-9-]{1,18}$/.test(account) ? ((await query(`{ host(account: "${account}") { account hostKey domains } }`)).host as { account: string; hostKey: string; domains: string[] } | null) : null;
        const got = await helper.ask<Opening & { body: string }>({ do: "open", domain, answer: hex(answer), host: row?.account ?? "", key: row?.hostKey ?? "", domains: row?.domains ?? [] });
        return { ...got, body: unhex(got.body) };
    },
    // (This stand-in for the plugin asks nobody and checks no list: what the plugin checks and asks is proven in
    // the plugin's own tests. Here the orders are real and the node checks them.)
    async treeRoot(domain, last, _tree, files) {
        const block = unhex((await helper.ask<{ block: string }>({ do: "treeSeal", files: files.map((f) => ({ ...f, sealedKey: hex(f.sealedKey), parts: f.parts.map(hex) })) })).block);
        const update = unhex((await helper.ask<{ body: string }>({ do: "root", domain, last: hex(last), root: hex(await rawCid(block)), bytes: files.reduce((sum, f) => sum + f.size, 0), files: files.length })).body);
        return { block, update };
    },
    async dropBody(domain, last, _tree, cids) {
        const sequence = last.length ? (await helper.ask<{ sequence: number }>({ do: "seen", domain, sent: "", ack: hex(last) })).sequence : 0;
        return unhex((await helper.ask<{ body: string }>({ do: "dropBody", domain, sequence, cids: cids.map(hex) })).body);
    },
    async keptBlocks(list) {
        const got = await helper.ask<{ blocks: { cid: string; size: number; read: number; readers: number; storedMs: number; held: boolean }[]; more: boolean; nowMs: number }>({ do: "keptBlocks", list: hex(list) });
        return { ...got, blocks: got.blocks.map((b) => ({ ...b, cid: unhex(b.cid) })) };
    },
    async seen(domain, sent, ack): Promise<Seen> {
        if (!ack.length && !sent.length) return { state: "ok", why: "", root: new Uint8Array(), sequence: 0, bytes: 0, files: 0, hostBytes: 0 };
        const got = await helper.ask<Seen & { root: string }>({ do: "seen", domain, sent: hex(sent), ack: hex(ack) });
        return { ...got, root: unhex(got.root) };
    },
    async sealKeys(count) {
        return (await helper.ask<{ key: string; sealed: string }[]>({ do: "sealKeys", count })).map((k) => ({ key: unhex(k.key), sealed: unhex(k.sealed) }));
    },
    async openKeys(sealed) {
        return (await helper.ask<string[]>({ do: "openKeys", sealed: sealed.map(hex) })).map(unhex);
    },
    async permitBody(domain, last, tree, path, read, readers) {
        const sequence = last.length ? (await helper.ask<{ sequence: number }>({ do: "seen", domain, sent: "", ack: hex(last) })).sequence : 0;
        const got = await helper.ask<{ files: { path: string; cid: string }[] | null }>({ do: "treeOpen", block: hex(tree) });
        const file = got.files?.find((f) => f.path === path);
        if (!file) throw new Error(`${path} is not in the list`);
        return unhex((await helper.ask<{ body: string }>({ do: "permitBody", domain, sequence, cids: [hex(cidFromText(file.cid)!)], read, readers })).body);
    },
    async statement(domain, body) {
        return helper.ask<Statement>({ do: "statement", domain, body: hex(body) });
    },
    async treeOpen(block) {
        const got = await helper.ask<{ files: (Omit<HostFile, "sealedKey" | "parts"> & { sealedKey: string; parts: string[] })[] | null }>({ do: "treeOpen", block: hex(block) });
        return got.files && got.files.map((f) => ({ ...f, sealedKey: unhex(f.sealedKey), parts: f.parts.map(unhex) }));
    },
});

const push = (actions: object[]) => execFileSync(env.WALK_PSIBASE!, ["push", "-a", API, "-"], { input: JSON.stringify(actions), stdio: ["pipe", "pipe", "pipe"] });

const bytesOf = (size: number, seed: number): Uint8Array => {
    const out = new Uint8Array(size);
    for (let i = 0; i < size; i++) out[i] = Math.imul(i + seed, 2654435761) >>> 24;
    return out;
};
const MB = 1048576;
const rate = (bytes: number, ms: number) => `${(bytes / MB / (ms / 1000)).toFixed(0)} MiB/s`;

describe.skipIf(!live)("a walk against two running hosts", () => {
    it(
        "uploads sealed, copies host to device, moves host to an outside host, and both hosts refuse what is not theirs",
        async () => {
            const told: string[] = [];
            // Each step is told as it ends, so a walk that stops says where.
            const say = { push: (line: string) => (told.push(line), process.stderr.write(`walk: ${line}\n`)) };
            // ---- an account of its own, with key roots (the vault's part, from a seed made here)
            const account = `walk${Math.random().toString(36).replace(/[^a-z]/g, "").slice(0, 6)}`;
            const seed = hex(crypto.getRandomValues(new Uint8Array(32)));
            const whoami = (await (await fetch(`${SCHEME}//x-files.${ROOT}:${PORT}/v1/whoami`, { headers: { Accept: "application/json" } })).json()) as { account: string; block: number };
            const chain = ((await (await fetch(`${SCHEME}//${ROOT}:${PORT}/native/admin/status`).catch(() => null))?.json().catch(() => null)) as unknown) ?? null;
            void chain;
            const chainId = env.WALK_CHAIN_ID!;
            execFileSync(env.WALK_PSIBASE!, ["create", "-a", API, "-i", account], { stdio: "pipe" });
            const helper = new Helper(seed, chainId, account);
            try {
                const roots = await helper.ask<{ encRoot: string; sigRoot: string; suite: number }>({ do: "roots" });
                push([
                    { sender: "prod", service: "tokens", method: "transfer", data: { token_id: 1, from: { trustee: "prod", beneficiary: "prod", kind: 0, tag: "" }, to: { trustee: "vserver", beneficiary: account, kind: 31, tag: "" }, amount: { value: 1000000 }, memo: "", data: "", flags: 0, terms: 0 } },
                ]);
                push([{ sender: account, service: "key-roots", method: "set", data: { expectVersion: 0, suite: roots.suite, encRoot: roots.encRoot, sigRoot: roots.sigRoot } }]);
                say.push(`account ${account}: created, key roots published (2 transactions; the only ones of this walk). Host of the network: ${whoami.account}`);
                await new Promise((r) => setTimeout(r, 2500));

                // ---- the seam: directly under the root, through "Home" otherwise
                const approved = new Set<string>();
                const outside = directTransport(SCHEME, OUTSIDE_PORT);
                const viaHome: Transport = async (domain, request) => {
                    if (!approved.has(domain)) throw new NotAllowed(domain, "not-approved", `Files may not contact ${domain}`);
                    return outside(domain, request);
                };
                const seam = new Seam({
                    root: ROOT,
                    direct: directTransport(SCHEME, PORT),
                    viaHome,
                    registered: async (domain) => ((await query(`{ claimants(domain: "${domain}") }`)).claimants as string[]).length > 0,
                });
                const keys = keysOf(helper);
                const hostA = new HostStore(ROOT, seam, keys);
                const hostB = new HostStore(OUTSIDE, seam, keys);
                const device = new DeviceStore(new MemoryDir());
                const transfers = new Transfers(() => [device, hostA, hostB], memoryJournal());

                // ---- a name under the root that is not a host: nothing is asked of it
                await expect(new HostStore(`${account}.${ROOT}`, seam, keys).list()).rejects.toMatchObject({ reason: "not-a-host" });

                // ---- speed (two hosts on this machine: the numbers say only that it works)
                for (const domain of [ROOT]) {
                    const speed = await measure(async () => {
                        const got = await seam.ask(domain, { method: "GET", path: "/ping" });
                        if (got.status !== 200) throw new Error("no answer");
                    });
                    say.push(`ping ${domain}: ${speed.ms} ms (${quality(speed.ms)})`);
                }

                // ---- upload to the network's host, sealed
                const small = bytesOf(4200, 1);
                const big = bytesOf(20 * MB + 12345, 2);
                const parts = Math.ceil(big.length / SEALED_PART);
                await device.put("notes.md", small.length, pieces(small));
                await device.put("video/holiday.mov", big.length, pieces(big));
                let t = performance.now();
                const up = await transfers.copy(device, "video/holiday.mov", hostA);
                say.push(`device -> ${ROOT} sealed: ${big.length} bytes in ${Math.round(performance.now() - t)} ms (${rate(big.length, performance.now() - t)}), id ${up.cid}`);
                await transfers.copy(device, "notes.md", hostA);
                // ---- TWO DEVICES AT ONCE at the real node (two stores, each with its own session and picture of the
                // ---- list): three writes begun together all land; a part of a sealed file is read by its parts.
                {
                    const second = new HostStore(ROOT, seam, keysOf(helper));
                    await second.list();
                    await Promise.all([hostA.put("two/a.bin", 1000, pieces(bytesOf(1000, 5))), second.put("two/b.bin", 2000, pieces(bytesOf(2000, 6))), second.put("two/c.bin", 30, pieces(bytesOf(30, 7)))]);
                    const listed = (await new HostStore(ROOT, seam, keysOf(helper)).list()).map((f) => `${f.path}:${f.size}`);
                    expect(listed).toEqual(expect.arrayContaining(["two/a.bin:1000", "two/b.bin:2000", "two/c.bin:30", `notes.md:${small.length}`, `video/holiday.mov:${big.length}`]));
                    const [from, to] = [SEALED_PART - 100, SEALED_PART + 4000];
                    expect(await second.read("video/holiday.mov", from, to)).toEqual(big.subarray(from, to + 1));
                    await second.delete("two/b.bin");
                    await second.delete("two/c.bin");
                    await hostA.delete("two/a.bin"); // refused once (the other device moved the root), read again, taken
                    say.push(`two devices writing at once at ${ROOT}: every write landed (the refused root moves read again and asked again); bytes ${from}..${to} of the sealed 20 MB file read by 2 of its parts`);
                    // ---- ONE REQUEST IN AN ENVELOPE (what a client plugin sends): the same answer as the door itself.
                    const packed = await helper.ask<{ body: string }>({ do: "envelope", method: "GET", path: "/whoami" });
                    const through = await fetch(`${SCHEME}//x-files.${ROOT}:${PORT}/v1/as`, { method: "POST", headers: { "Content-Type": "application/octet-stream" }, body: Buffer.from(packed.body, "hex") });
                    const opened = await helper.ask<{ status: number; body: string }>({ do: "envelopeAnswer", body: Buffer.from(await through.arrayBuffer()).toString("hex") });
                    const direct = Buffer.from(await (await fetch(`${SCHEME}//x-files.${ROOT}:${PORT}/v1/whoami`)).arrayBuffer()).toString("hex");
                    expect([through.status, opened.status]).toEqual([200, 200]);
                    expect(opened.body.slice(0, 80)).toBe(direct.slice(0, 80));
                    const closed = await helper.ask<{ status: number }>({ do: "envelopeAnswer", body: Buffer.from(await (await fetch(`${SCHEME}//x-files.${ROOT}:${PORT}/v1/as`, { method: "POST", body: Buffer.from((await helper.ask<{ body: string }>({ do: "envelope", method: "GET", path: "/stats" })).body, "hex") })).arrayBuffer()).toString("hex") });
                    expect(closed.status).toBe(401);
                    say.push("a request in an envelope (POST /v1/as) is answered as the door itself: whoami 200, stats without a session 401");
                }
                // ---- A CUT-OFF UPLOAD GONE ON FROM, at the real node: a second sealed file whose put is cut after
                // ---- two parts; going on (the key opened by the vault, the parts asked for by one byte each)
                // ---- stores only what is missing.
                {
                    const again = bytesOf(3 * MB + 4321, 77);
                    let kept: PutResume | undefined;
                    const cutBytes = (async function* () {
                        yield again.subarray(0, 2 * MB);
                        throw new Error("the page went away");
                    })();
                    await expect(hostA.put("cut.bin", again.length, cutBytes, { onPart: (state) => (kept = state) })).rejects.toThrow("the page went away");
                    expect(kept!.parts.length).toBe(2);
                    const before = seam.sent.filter((s) => s.path.startsWith("/block/")).length;
                    const whole = await hostA.put("cut.bin", again.length, pieces(again), { resume: kept, onPart: (state) => (kept = state), expect: await fileCid(again) });
                    const asked = seam.sent.filter((s) => s.path.startsWith("/block/")).length - before;
                    expect(await collect(hostA.get("cut.bin"))).toEqual(again);
                    // 2 parts asked for by a byte (held), 2 parts stored, the list stored: 5; then the 4 parts and the list read back.
                    say.push(`a sealed upload cut after 2 of 4 parts and gone on from: ${whole.size} bytes, the 2 parts the host held were not sent again (${asked} block requests to finish: 2 asked for, 2 stored, 1 list)`);
                    expect(asked).toBe(5);
                    await hostA.delete("cut.bin");
                }
                expect(up.cid).toBe(await fileCid(big));
                expect((await hostA.list()).map((f) => [f.path, f.sealed])).toEqual([
                    ["notes.md", true],
                    ["video/holiday.mov", true],
                ]);
                expect(hostA.account).toBe(whoami.account);
                const statsA = await hostA.hostStats();
                say.push(`${ROOT} says: ${statsA.bytes} bytes in ${statsA.blocks} blocks, quota ${statsA.quota}, storage price ${statsA.storagePrice}`);
                // The account in every app, asked with this app's session: here the one app, and the same figures.
                const useA = await hostA.accountUse();
                expect(useA.apps.map((a) => [a.app, a.bytes, a.blocks])).toEqual([["ipfs", statsA.bytes, statsA.blocks]]);
                expect([useA.owed, useA.grace, useA.balance]).toEqual([statsA.owed, statsA.grace, statsA.balance]);
                expect((await seam.send(ROOT, { method: "GET", path: "/whoami", json: true })).status).toBe(200);
                // The file's sealed parts, the small file's one part, and ONE tree: the tree before it is gone.
                expect(statsA.blocks).toBe(parts + 1 + 1);

                // ---- a second "device" (a new session, nothing remembered) sees the same files and reads them
                const again = new HostStore(ROOT, new Seam({ root: ROOT, direct: directTransport(SCHEME, PORT), viaHome, registered: async () => true }), keys);
                t = performance.now();
                expect((await readBack(again, "video/holiday.mov")).cid).toBe(up.cid);
                say.push(`${ROOT} -> read back whole and checked: ${Math.round(performance.now() - t)} ms (${rate(big.length, performance.now() - t)})`);
                expect(await again.root()).toBe(await hostA.root());

                // ---- host -> device
                await device.delete("video/holiday.mov");
                t = performance.now();
                await transfers.copy(hostA, "video/holiday.mov", device);
                // (Compared as bytes: the test runner's own deep comparison of 20 MiB runs out of memory.)
                expect(Buffer.from(await collect(device.get("video/holiday.mov"))).equals(Buffer.from(big))).toBe(true);
                say.push(`${ROOT} -> device: ${Math.round(performance.now() - t)} ms (${rate(big.length, performance.now() - t)})`);

                // ---- the outside host: refused until "Home" has the person's yes; then move host -> host
                const refused = await transfers.move(hostA, "video/holiday.mov", hostB).catch((e) => e);
                expect(refused).toBeInstanceOf(NotAllowed);
                expect((refused as NotAllowed).reason).toBe("not-approved");
                approved.add(OUTSIDE);
                t = performance.now();
                const moved = await transfers.move(hostA, "video/holiday.mov", hostB);
                say.push(`${ROOT} -> ${OUTSIDE} moved (copy, read back, delete): ${Math.round(performance.now() - t)} ms`);
                expect(moved).toMatchObject({ phase: "done", cid: up.cid });
                expect(hostB.account).toBe("hostb");
                expect(await hostA.stat("video/holiday.mov")).toBeNull();
                expect((await readBack(hostB, "video/holiday.mov")).cid).toBe(up.cid);
                expect((await hostA.hostStats()).blocks).toBe(1 + 1);
                expect((await hostB.hostStats()).blocks).toBe(parts + 1);
                expect(new Set(seam.sent.filter((s) => s.domain === OUTSIDE).map((s) => s.how))).toEqual(new Set(["home"]));

                // ---- "also kept at"
                const lists = [
                    { store: device, files: await device.list() },
                    { store: hostA, files: await hostA.list() },
                    { store: hostB, files: await hostB.list() },
                ];
                expect(alsoAt(lists, hostB.id, up.cid)).toEqual(["local"]);
                expect(alsoAt(lists, device.id, await fileCid(small))).toEqual([ROOT]);

                // ---- A STATEMENT FOR HOST A IS REFUSED BY HOST B (a real statement, relayed)
                const hello = await keys.hello(ROOT);
                const answer = await seam.ask(ROOT, { method: "POST", path: "/challenge", body: hello });
                const forA = await keys.open(ROOT, answer.body);
                expect(forA.state).toBe("ok");
                const atB = await outside(OUTSIDE, { method: "POST", path: "/session", body: forA.body });
                expect(atB.status).toBe(403);
                // (B refuses it at the first thing it checks: the nonce in it is A's, made with A's secret, not one of B's.)
                expect(new TextDecoder().decode(atB.body)).toContain("not one of this host's");
                // ... and taken once by A, then refused (replay).
                const first = await seam.send(ROOT, { method: "POST", path: "/session", body: forA.body });
                const second = await seam.send(ROOT, { method: "POST", path: "/session", body: forA.body });
                expect([first.status, second.status]).toEqual([200, 403]);
                // ---- A's token opens nothing at B; another account reads none of this one's blocks.
                const tokenA = (JSON.parse(new TextDecoder().decode((await seam.send(ROOT, { method: "POST", path: "/session", body: (await keys.open(ROOT, (await seam.ask(ROOT, { method: "POST", path: "/challenge", body: await keys.hello(ROOT) })).body)).body, json: true })).body)) as { token: string }).token.toLowerCase();
                expect((await outside(OUTSIDE, { method: "GET", path: "/stats", token: tokenA })).status).toBe(401);
                // ---- A NODE ANSWERING FOR A DOMAIN ITS ACCOUNT DID NOT REGISTER signs nothing
                const cross = await directTransport(SCHEME, PORT)(ROOT, { method: "POST", path: "/challenge", body: await keys.hello(OUTSIDE) });
                expect(cross.status).toBe(400);

                // ---- SOMEBODY IN THE MIDDLE of the way to the outside host
                const realB = directTransport(SCHEME, OUTSIDE_PORT);
                const between = (via: (request: HostRequest) => Promise<HostAnswer>) => {
                    const seamBetween = new Seam({ root: ROOT, direct: directTransport(SCHEME, PORT), viaHome: (_domain, request) => via(request), registered: async () => true });
                    return { seam: seamBetween, store: new HostStore(OUTSIDE, seamBetween, keys) };
                };
                const flipped = (answer: HostAnswer): HostAnswer => ({ ...answer, body: answer.body.map((b, i) => (i === answer.body.length >> 1 ? b ^ 1 : b)) });
                // (One that only passes things along changes nothing: the control.)
                expect((await between((request) => realB(OUTSIDE, request)).store.list()).map((f) => f.path)).toEqual(["video/holiday.mov"]);
                // 1. It answers the question itself, as the host's account, with a key of its own: not the key on chain.
                const impostor = between(async (request) =>
                    request.path === "/challenge" ? { status: 200, state: "", body: unhex((await helper.ask<{ body: string }>({ do: "impostor", hello: hex(request.body!), account: "hostb" })).body) } : realB(OUTSIDE, request),
                );
                const refusedImpostor = await impostor.store.list().catch((e) => e);
                expect(refusedImpostor).toMatchObject({ state: "not-verified" });
                expect(impostor.seam.sent.map((s) => s.path)).toEqual(["/challenge"]);
                say.push(`in the middle, answering with its own key: refused ("${(refusedImpostor as Error).message}"); nothing was sent after the question`);
                // 2. It hands the traffic to another host's node (a real one, with a real key on chain: the network's).
                const elsewhere = between((request) => directTransport(SCHEME, PORT)(ROOT, request));
                const refusedElsewhere = await elsewhere.store.list().catch((e) => e);
                expect(refusedElsewhere).toMatchObject({ state: "not-verified" });
                expect(elsewhere.seam.sent.map((s) => s.path)).toEqual(["/challenge"]);
                say.push(`in the middle, handing over to another host's node: refused ("${(refusedElsewhere as Error).message}")`);
                // 3. It passes the question and the session along untouched, and changes what comes back.
                const changedRoot = await between(async (request) => (request.method === "GET" && request.path === "/root" ? flipped(await realB(OUTSIDE, request)) : realB(OUTSIDE, request))).store.list().catch((e) => e);
                expect(changedRoot).toMatchObject({ state: "not-verified" });
                const changedBlock = await between(async (request) => (request.method === "GET" && request.path.startsWith("/block/") ? flipped(await realB(OUTSIDE, request)) : realB(OUTSIDE, request))).store.list().catch((e) => e);
                expect(String(changedBlock)).toMatch(/not the part that was asked for/);
                const changedStatement = await between(async (request) => (request.path === "/statement" ? flipped(await realB(OUTSIDE, request)) : realB(OUTSIDE, request))).store.statement().catch((e) => e);
                expect(changedStatement).toMatchObject({ state: "not-verified" });
                say.push("in the middle, changing a root, a part, a statement on the way back: each refused by the client");

                // ---- WHO MAY READ A FILE: its owner alone, until the owner says otherwise. Then: anyone signed in;
                // ---- or anyone at all, in parts (as a player reads a video), with no sign-in, the owner paying
                const clip = bytesOf(3 * MB + 777, 5);
                await device.put("clip.mp4", clip.length, pieces(clip));
                await transfers.copy(device, "clip.mp4", hostB, "clip.mp4", "ask", false);
                const pub = (id: string) => `${SCHEME}//x-files.${OUTSIDE}:${OUTSIDE_PORT}/v1/read/${account}/ipfs/${id}`;
                const clipId = await fileCid(clip);
                const anonymous = async (id: string) => {
                    const answer = await fetch(pub(id), { headers: { Range: "bytes=0-" } });
                    return [answer.status, answer.headers.get("x-files-state")];
                };
                expect(await anonymous(clipId)).toEqual([401, "sign-in"]);
                // Anyone signed in: not somebody who is not; the owner, by the same door, with the session.
                expect(await hostB.permit("clip.mp4", "signed-in")).toBe(clipId);
                expect(await anonymous(clipId)).toEqual([401, "sign-in"]);
                const own = await hostB.readOf(account, clipId, MB + 10, MB + 19);
                expect([own.size, Buffer.from(own.bytes).equals(Buffer.from(clip.subarray(MB + 10, MB + 20)))]).toEqual([clip.length, true]);
                // A file that is not there is answered as one that may not be read.
                await expect(hostB.readOf(account, await fileCid(bytesOf(99, 9)))).rejects.toMatchObject({ state: "not-listed" });
                expect(await hostB.permit("clip.mp4", "public")).toBe(clipId);
                const read: Uint8Array[] = [];
                let at = 0;
                t = performance.now();
                while (at < clip.length) {
                    const answer = await fetch(`${pub(clipId)}?type=video/mp4`, { headers: { Range: `bytes=${at}-` } });
                    const body = new Uint8Array(await answer.arrayBuffer());
                    expect([answer.status, answer.headers.get("content-range"), answer.headers.get("content-type"), answer.headers.get("x-content-type-options")]).toEqual([206, `bytes ${at}-${at + body.length - 1}/${clip.length}`, "video/mp4", "nosniff"]);
                    read.push(body);
                    at += body.length;
                }
                expect(read.length).toBe(4);
                expect(Buffer.concat(read).equals(Buffer.from(clip))).toBe(true);
                say.push(`public file at ${OUTSIDE}: ${clip.length} bytes read by ranges with no sign-in in ${read.length} answers, ${Math.round(performance.now() - t)} ms, every byte the same`);
                const inside = await fetch(pub(clipId), { headers: { Range: `bytes=${MB + 10}-${MB + 19}` } });
                expect(Buffer.from(await inside.arrayBuffer()).equals(Buffer.from(clip.subarray(MB + 10, MB + 20)))).toBe(true);
                const whole = await fetch(pub(clipId));
                expect([whole.status, whole.headers.get("x-files-size")]).toEqual([400, String(clip.length)]);
                expect((await fetch(pub(clipId), { headers: { Range: `bytes=${clip.length}-` } })).status).toBe(416);
                // The sealed file beside it stays the account's own.
                expect(await anonymous(up.cid)).toEqual([401, "sign-in"]);
                // Counted to the account whose file it is.
                expect((await hostB.hostStats()).publicOut).toBe(clip.length + 10);

                // ---- THE STATEMENT: the host's signed word on the month, checked against its key on chain
                const statement = await hostB.statement();
                const numbers = await hostB.hostStats();
                expect(statement).toMatchObject({ state: "ok", closed: false, publicOut: clip.length + 10, bytes: numbers.bytes, blocks: numbers.blocks, relayBytes: 0 });
                expect(statement.bytesIn).toBeGreaterThan(big.length + clip.length);
                expect(await hostB.statements()).toEqual([statement.period]);
                say.push(`statement of ${OUTSIDE} for ${statement.period}: kept ${statement.bytes} bytes in ${statement.blocks} blocks, in ${statement.bytesIn}, out ${statement.bytesOut}, public ${statement.publicOut}, ${statement.requests} requests, prices ${statement.storagePrice}/GB-month ${statement.netPrice}/GB, charge ${statement.charge}; the host lets an account run up ${statement.grace}, left ${numbers.left}`);

                // ---- taken back: nobody reads it any more
                await hostB.permit("clip.mp4", "list");
                expect(await anonymous(clipId)).toEqual([401, "sign-in"]);

                // ---- THE RELAY: none, until the node's owner says where it is and shares its secret
                expect(await hostB.ice()).toBeNull();
                if (OUTSIDE_SOCKET) {
                    const secret = hex(crypto.getRandomValues(new Uint8Array(24)));
                    const urls = [`stun:turn.${OUTSIDE}:3478`, `turn:turn.${OUTSIDE}:3478?transport=udp`];
                    try {
                        owner("/unlock", { secret: readFileSync(env.WALK_HOSTB_KEY_FILE!, "utf8").trim(), relay_secret: secret });
                        const set = owner("/config", { account: "hostb", relay: urls });
                        expect(set.relay).toEqual(urls);
                        expect(JSON.stringify(set)).not.toContain(secret);
                        const ice = (await hostB.ice())!;
                        expect(ice.urls).toEqual(urls);
                        // What the relay computes from the name and the shared secret is what the account was given.
                        const relay = await helper.ask<{ credential: string; user: [string, string] }>({ do: "relayPassword", secret, username: ice.username });
                        expect([relay.credential, relay.user]).toEqual([ice.credential, [account, "ipfs"]]);
                        expect(ice.expiresMs - Date.now()).toBeGreaterThan(50 * 60_000);
                        // The relay's report of a session that ended, from the node's owner: counted once, into the same month.
                        const session = `walk-${ice.username}`;
                        expect(owner("/relay-usage", { entries: [{ id: session, username: ice.username, bytes: 123456 }] })).toMatchObject({ counted: 1 });
                        expect(owner("/relay-usage", { entries: [{ id: session, username: ice.username, bytes: 123456 }] })).toMatchObject({ counted: 0, counted_before: 1 });
                        expect((await hostB.statement()).relayBytes).toBe(123456);
                        say.push(`relay of ${OUTSIDE}: credential for ${ice.username} good for ${Math.round((ice.expiresMs - Date.now()) / 60000)} min, the same the relay computes; 123456 relay bytes reported once and in the statement`);
                    } finally {
                        owner("/config", { account: "hostb", relay: [] });
                    }
                    expect(await hostB.ice()).toBeNull();
                }

                // ---- A REAL RELAY beside the node (asked for with WALK_RELAY_URL, …: a coturn on this machine, RELAY.md)
                if (OUTSIDE_SOCKET && env.WALK_RELAY_URL) {
                    const url = env.WALK_RELAY_URL;
                    const secret = readFileSync(env.WALK_RELAY_SECRET_FILE!, "utf8").trim();
                    const pair = (username: string, credential: string, megabytes: number) =>
                        JSON.parse(execFileSync("node", [env.WALK_RELAY_PAIR!, url, username, credential, String(megabytes)], { encoding: "utf8", timeout: 120_000 }).trim().split("\n").pop()!) as { connected: boolean; pairs?: string[]; same?: boolean; sent?: number; errors?: string[] };
                    const report = () => execFileSync("sh", [env.WALK_RELAY_SCRIPT!, env.WALK_RELAY_LOG!, OUTSIDE_SOCKET, `x-files.${OUTSIDE}:${OUTSIDE_PORT}`], { encoding: "utf8" });
                    const listing = await hostB.hostStats();
                    const register = (netPrice: string, creditLimit: string) => {
                        push([{ sender: "hostb", service: "hosts", method: "register", data: { cpu_price: listing.cpuPrice, net_price: netPrice, storage_price: listing.storagePrice, credit_limit: creditLimit } }]);
                    };
                    try {
                        owner("/unlock", { secret: readFileSync(env.WALK_HOSTB_KEY_FILE!, "utf8").trim(), relay_secret: secret });
                        owner("/config", { account: "hostb", relay: [url] });
                        const ice = (await hostB.ice())!;
                        // TWO BROWSER PEERS, CONNECTED ONLY THROUGH THE RELAY, with the credential the node gave.
                        const call = pair(ice.username, ice.credential, 2);
                        expect(call).toMatchObject({ connected: true, same: true, pairs: ["a: relay -> relay", "b: relay -> relay"] });
                        // A password that is not the node's: the relay lets nobody in.
                        expect(pair(ice.username, `x${ice.credential}`, 1)).toMatchObject({ connected: false });
                        // An ended one (the name says when it ends; the password is right for the name).
                        const ended = `${Math.floor(Date.now() / 1000) - 60}:${account}.ipfs`;
                        expect(pair(ended, (await helper.ask<{ credential: string }>({ do: "relayPassword", secret, username: ended })).credential, 1)).toMatchObject({ connected: false });
                        // WHAT THE RELAY CARRIED, read from its own log by the operator's script, is in the signed statement, once.
                        const before = (await hostB.statement()).relayBytes;
                        await new Promise((r) => setTimeout(r, 1500));
                        const first = report();
                        const carried = (await hostB.statement()).relayBytes - before;
                        expect(carried).toBeGreaterThan(2 * 2 * MB);
                        expect(carried).toBeLessThan(2 * 2 * MB * 1.25);
                        writeFileSync(`${env.WALK_RELAY_LOG}.posted`, "0");
                        const again = report();
                        expect((await hostB.statement()).relayBytes - before).toBe(carried);
                        say.push(`REAL RELAY ${url}: two browser peers connected only through it with the node's credential, 2 MiB carried and the same; a forged and an ended credential let nobody in; the relay's log posted by relay-usage.sh: ${carried} relay bytes in the signed statement (${first.trim().split("\n").pop()}), the whole log posted again adds nothing (${again.trim().split("\n").pop()})`);
                        // NOTHING LEFT, NO CREDENTIAL: at a price, with nothing the host lets an account run up.
                        register(String(1_000_000_000), "0");
                        await new Promise((r) => setTimeout(r, 2500));
                        await expect(hostB.ice()).rejects.toMatchObject({ state: "over-allowance" });
                        // ...unless the node's administrator carries the account.
                        owner("/grace", { account, unlimited: true });
                        expect((await hostB.ice())?.username).toMatch(new RegExp(`:${account}\\.ipfs$`));
                        expect((await hostB.hostStats()).unlimited).toBe(true);
                        owner("/grace", { account });
                        await expect(hostB.ice()).rejects.toMatchObject({ state: "over-allowance" });
                        say.push("with nothing left (a price, and no credit from the host): no relay credential; carried by the node's administrator (unlimited): given; cleared: refused again");
                    } finally {
                        register(listing.netPrice, listing.creditLimit);
                        owner("/grace", { account });
                        owner("/config", { account: "hostb", relay: [] });
                        await new Promise((r) => setTimeout(r, 2500));
                    }
                }

                // ---- PAID IN ADVANCE (asked for with WALK_DEPOSIT=<the token's number>): the account's deposit with the
                // ---- outside host in the token ledger, the host's claim against its signed statement, taking the rest back
                if (env.WALK_DEPOSIT) {
                    const token = Number(env.WALK_DEPOSIT);
                    const own = (who: string) => ({ trustee: who, beneficiary: who, kind: 0, tag: "" });
                    const deposit = { trustee: "hosts", beneficiary: account, kind: 16, tag: BigInt(0).toString(16).padStart(32, "0") };
                    deposit.tag = (await helper.ask<{ tag: string }>({ do: "depositTag", host: "hostb" })).tag;
                    const pay = (sender: string, from: object, to: object, value: number) => ({ sender, service: "tokens", method: "transfer", data: { token_id: token, from, to, amount: { value }, memo: "", data: "", flags: 0, terms: 0 } });
                    const block = () => new Promise((r) => setTimeout(r, 2500));
                    expect((await hostB.hostStats()).balance).toBe("0");
                    // The account accepts the token and is paid some; then ITS OWN transfer to its deposit's address.
                    push([{ sender: account, service: "tokens", method: "accept", data: { token_id: token } }, { sender: account, service: "tokens", method: "setState", data: { token_id: token, state: 1 } }]);
                    push([pay("prod", own("prod"), own(account), 100_000)]);
                    push([pay(account, own(account), deposit, 60_000)]);
                    await block();
                    // NO CAP, NO DEPOSIT: the money is at the address, and the host neither counts nor draws it until
                    // the account says how much it may draw in a month. Then it counts, and a claim above the cap is
                    // refused by the chain.
                    expect((await hostB.hostStats()).balance).toBe("0");
                    const draw = (amount: number, period: number) => push([{ sender: "hostb", service: "hosts", method: "claim", data: { account, app: "ipfs", period, amount, statement: "07".repeat(32).toUpperCase() } }]);
                    expect(() => draw(1, 202612)).toThrow();
                    push([{ sender: account, service: "hosts", method: "setCap", data: { host: "hostb", cap: 30_000 } }]);
                    await block();
                    const paid = await hostB.hostStats();
                    expect(paid.balance).toBe("60000");
                    expect(BigInt(paid.left)).toBe(60_000n + BigInt(paid.grace) - BigInt(paid.owed));
                    // THE HOST DRAWS, naming the month and the statement it signed; never more than is there.
                    const stated = await hostB.statement();
                    expect(stated).toMatchObject({ balance: 60_000 });
                    expect(stated.digest).toMatch(/^[0-9a-f]{64}$/);
                    const claim = (amount: number) => push([{ sender: "hostb", service: "hosts", method: "claim", data: { account, app: "ipfs", period: stated.period, amount, statement: stated.digest.toUpperCase() } }]);
                    expect(() => claim(60_001)).toThrow();
                    expect(() => claim(30_001)).toThrow();
                    claim(25_000);
                    await block();
                    const drawn = await hostB.hostStats();
                    expect(drawn.balance).toBe("35000");
                    say.push(`PAID IN ADVANCE at ${OUTSIDE}: 60000 deposited by the account's own transfer, read by the node from the ledger (left ${paid.left}); the host drew 25000 naming ${stated.period} and the statement's digest (nothing counted or drawn until the account set its cap, 30000 a month; a claim of 30001 refused by the cap, of 60001 by the ledger); balance 35000, owed ${paid.owed} -> ${drawn.owed}`);
                    // TAKING THE REST BACK: notice, the host's wait (set to none here), then the account's own action.
                    push([{ sender: "hostb", service: "hosts", method: "setNotice", data: { seconds: 0 } }]);
                    expect(() => push([{ sender: account, service: "hosts", method: "takeBack", data: { host: "hostb" } }])).toThrow();
                    push([{ sender: account, service: "hosts", method: "giveNotice", data: { host: "hostb" } }]);
                    await block();
                    push([{ sender: account, service: "hosts", method: "takeBack", data: { host: "hostb" } }]);
                    push([{ sender: "hostb", service: "hosts", method: "setNotice", data: { seconds: 7 * 86400 } }]);
                    await block();
                    expect((await hostB.hostStats()).balance).toBe("0");
                    say.push("notice given and, the wait over, the rest (35000) taken back by the account: balance 0");
                }

                // ---- (asked for with WALK_VIDEO=<a file>: it is left at the outside host, public, and its address written beside it, for a player to try)
                if (env.WALK_VIDEO) {
                    const video = new Uint8Array(readFileSync(env.WALK_VIDEO));
                    await device.put("walk-video", video.length, pieces(video));
                    await transfers.copy(device, "walk-video", hostB, "walk-video", "replace", false);
                    writeFileSync(`${env.WALK_VIDEO}.url`, `${pub(await hostB.permit("walk-video", "public"))}?type=video/webm`);
                    say.push(`left public at ${OUTSIDE}: ${video.length} bytes in ${Math.ceil(video.length / MB)} blocks`);
                }

                // ---- THE SWEEP, at real hosts: the host lists what it keeps with when each block was stored and its
                // own clock; everything the walk stored is under 24 hours old, so a sweep reads the lists and DROPS
                // NOTHING, and every file is still whole. (That old leftovers go is proven with played hosts, whose
                // clock can be moved: stores.test.ts, and the Rust library's tests/sweep.rs.)
                for (const host of [hostA, hostB]) {
                    const before = (await host.list()).map((f) => f.path);
                    expect(await host.sweep()).toBe(0);
                    expect((await host.list()).map((f) => f.path)).toEqual(before);
                }
                say.push("a sweep at each host read the host's list of blocks and dropped nothing: all are under 24 hours old");

                // ---- clean up what the walk stored
                await hostB.delete("clip.mp4");
                await hostB.delete("video/holiday.mov");
                await hostA.delete("notes.md");
                say.push(`requests that left: ${seam.sent.length} (${seam.sent.filter((s) => s.how === "home").length} through the stand-in for Home)`);
            } finally {
                helper.stop();
                console.log(told.join("\n"));
            }
        },
        240_000,
    );
});
